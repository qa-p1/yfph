import 'dart:async';
import 'dart:typed_data';

import 'package:flutter_webrtc/flutter_webrtc.dart';
import 'package:yfph/core/log.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/rtc_wire.dart';

/// Computes video max bitrate in bits/sec per `docs/architecture.md`:
/// 720p -> 4 Mbps, 1080p -> 10 Mbps, 4K -> 30 Mbps, multiplied by 1.5 at 60 fps.
int videoMaxBitrateBps({required int res, required int fps}) {
  final base = switch (res) {
    >= 2160 => 30_000_000,
    >= 1080 => 10_000_000,
    _ => 4_000_000,
  };
  return fps >= 60 ? (base * 3) ~/ 2 : base;
}

/// Reorders SDP video `m=video` payload types so H.264 is preferred first, then VP8.
String preferH264ThenVp8(String sdp) {
  final lines = sdp.split('\r\n');
  final h264 = <String>[];
  final vp8 = <String>[];
  for (final l in lines) {
    final m = RegExp(r'^a=rtpmap:(\d+)\s+([A-Za-z0-9_-]+)/').firstMatch(l);
    if (m != null) {
      final pt = m.group(1)!;
      final codec = m.group(2)!.toUpperCase();
      if (codec == 'H264') h264.add(pt);
      if (codec == 'VP8') vp8.add(pt);
    }
  }
  if (h264.isEmpty && vp8.isEmpty) return sdp;
  final preferred = [...h264, ...vp8];
  return lines
      .map((l) {
        if (!l.startsWith('m=video ')) return l;
        final parts = l.split(' ');
        if (parts.length <= 3) return l;
        final head = parts.sublist(0, 3);
        final pts = parts.sublist(3);
        final ordered = <String>[
          for (final p in preferred)
            if (pts.contains(p)) p,
          for (final p in pts)
            if (!preferred.contains(p)) p,
        ];
        return [...head, ...ordered].join(' ');
      })
      .join('\r\n');
}

/// Asks the other side for stereo sound. Without it WebRTC plays one channel only.
String wantStereo(String sdp) {
  final pt = RegExp(r'a=rtpmap:(\d+) opus/48000', caseSensitive: false).firstMatch(sdp)?.group(1);
  if (pt == null || sdp.contains('sprop-stereo=1')) return sdp;
  final line = RegExp('(a=fmtp:$pt [^\r\n]*)');
  if (line.hasMatch(sdp)) {
    return sdp.replaceFirstMapped(line, (m) => '${m[1]};stereo=1;sprop-stereo=1');
  }
  return sdp.replaceFirstMapped(
    RegExp('(a=rtpmap:$pt [^\r\n]*\r\n)'),
    (m) => '${m[1]}a=fmtp:$pt stereo=1;sprop-stereo=1\r\n',
  );
}

/// The name of an offer: its first `ice-ufrag`, which is new every time.
String offerId(String sdp) => RegExp(r'a=ice-ufrag:(\S+)').firstMatch(sdp)?.group(1) ?? '';

const _config = <String, Object?>{
  // Everything stays between the two devices, so no server helps to connect.
  'iceServers': <Object?>[],
  'sdpSemantics': 'unified-plan',
  'bundlePolicy': 'max-bundle',
  'tcpCandidatePolicy': 'enabled',
};

/// One WebRTC connection for the stream [name]. A connection that broke is replaced by a new one.
abstract class _Link {
  _Link(this._wire, this.name);

  final RtcWire _wire;
  final String name;
  RTCPeerConnection? _pc;
  StreamSubscription<WireMessage>? _sub;
  final List<RTCIceCandidate> _early = [];
  bool _ready = false;

  /// The offer that this connection began with. What is about an older one is not for us.
  String _of = '';

  bool _mine(String? of) => of == null || of == _of;
  bool _closed = true;
  Timer? _again;

  void Function(Uint8List data)? onData;
  RTCDataChannel? _data;

  bool get isOpen => !_closed;

  /// The connection broke. Senders offer again; receivers wait for the next offer.
  void _broken();

  Future<RTCPeerConnection> _open() async {
    _ready = false;
    _early.clear();
    final pc = await createPeerConnection(_config);
    _pc = pc;
    pc.onIceCandidate = (c) {
      if (_pc != pc || c.candidate == null || c.candidate!.isEmpty) return;
      _wire.sendSignal(
        RtcIceMessage(s: name, c: c.candidate!, mid: c.sdpMid, line: c.sdpMLineIndex),
      );
    };
    pc.onConnectionState = (state) {
      if (_pc != pc || _closed) return;
      YfLog.info('rtc', '$name: ${state.name}');
      switch (state) {
        case RTCPeerConnectionState.RTCPeerConnectionStateFailed:
          _again?.cancel();
          _broken();
        case RTCPeerConnectionState.RTCPeerConnectionStateDisconnected:
          // A short dropout heals by itself.
          _again?.cancel();
          _again = Timer(const Duration(seconds: 3), _broken);
        case RTCPeerConnectionState.RTCPeerConnectionStateConnected:
          _again?.cancel();
        default:
          break;
      }
    };
    return pc;
  }

  void _useData(RTCDataChannel ch) {
    _data = ch;
    ch.onMessage = (m) {
      if (m.isBinary) onData?.call(m.binary);
    };
  }

  /// Sends small, fresh data like controller positions. Dropped while there is no connection.
  void sendData(Uint8List bytes) {
    final ch = _data;
    if (ch?.state != RTCDataChannelState.RTCDataChannelOpen) return;
    unawaited(ch!.send(RTCDataChannelMessage.fromBinary(bytes)).catchError((Object _) {}));
  }

  Future<void> _candidate(RtcIceMessage m) async {
    final c = RTCIceCandidate(m.c, m.mid, m.line);
    final pc = _pc;
    if (!_ready || pc == null) {
      _early.add(c);
      return;
    }
    await pc.addCandidate(c);
  }

  Future<void> _remoteSet() async {
    _ready = true;
    final early = List.of(_early);
    _early.clear();
    for (final c in early) {
      await _pc?.addCandidate(c);
    }
  }

  Future<void> _drop() async {
    _again?.cancel();
    _data = null;
    final pc = _pc;
    _pc = null;
    if (pc != null) {
      try {
        await pc.close();
        await pc.dispose();
      } catch (_) {}
    }
  }

  Future<void> stop() async {
    if (_closed) return;
    _closed = true;
    _wire.sendSignal(RtcCloseMessage(s: name, of: _of));
    await _sub?.cancel();
    _sub = null;
    await _drop();
  }
}

/// Sends one track, or only data, from this phone to the computer.
class RtcSender extends _Link {
  RtcSender(super.wire, super.name);

  MediaStreamTrack? _track;
  MediaStream? _stream;
  MediaStream? _sound;
  int _most = 0;
  bool _withData = false;
  RTCRtpSender? _sender;

  Future<void> start({
    MediaStreamTrack? track,
    MediaStream? stream,
    MediaStream? sound,
    int maxBitrate = 0,
    bool data = false,
  }) async {
    await stop();
    _closed = false;
    _track = track;
    _stream = stream;
    _sound = sound;
    _most = maxBitrate;
    _withData = data;
    _sub = _wire.signals.listen((m) => unawaited(_onSignal(m)));
    await _offer();
  }

  Future<void> _offer() async {
    await _drop();
    if (_closed) return;
    final pc = await _open();
    final track = _track;
    if (track != null) {
      _sender = await pc.addTrack(track, _stream!);
    }
    final sound = _sound;
    if (sound != null) {
      for (final t in sound.getAudioTracks()) {
        await pc.addTrack(t, sound);
      }
    }
    if (_withData) {
      _useData(
        await pc.createDataChannel(
          name,
          RTCDataChannelInit()
            ..ordered = false
            ..maxRetransmits = 0,
        ),
      );
    }
    final offer = await pc.createOffer(const {});
    if (_closed || _pc != pc) return;
    final sdp = preferH264ThenVp8(offer.sdp ?? '');
    await pc.setLocalDescription(RTCSessionDescription(sdp, offer.type));
    await _limit();
    _of = offerId(sdp);
    _wire.sendSignal(RtcOfferMessage(s: name, sdp: sdp));
    // An offer that got lost with the link is made again.
    _again?.cancel();
    _again = Timer(const Duration(seconds: 6), () {
      if (!_ready) _broken();
    });
  }

  Future<void> _limit() async {
    final s = _sender;
    if (s == null || _most == 0) return;
    try {
      final p = s.parameters;
      final e = p.encodings;
      if (e == null || e.isEmpty) return;
      e.first.maxBitrate = _most;
      // Smooth movement matters more in a call than the last bit of sharpness.
      p.degradationPreference = RTCDegradationPreference.BALANCED;
      await s.setParameters(p);
    } catch (e) {
      YfLog.warn('rtc', '$name: no bitrate limit');
    }
  }

  /// Sends another track in place of the first one, like after a lens change.
  Future<void> replace(MediaStreamTrack track, MediaStream stream, {int? maxBitrate}) async {
    _track = track;
    _stream = stream;
    _most = maxBitrate ?? _most;
    if (_closed) return;
    await _sender?.replaceTrack(track);
    await _limit();
  }

  @override
  void _broken() {
    if (!_closed) unawaited(_offer());
  }

  Future<void> _onSignal(WireMessage m) async {
    try {
      switch (m) {
        case RtcAnswerMessage(:final s, :final sdp, :final of) when s == name && _mine(of):
          if (_ready) return;
          await _pc?.setRemoteDescription(RTCSessionDescription(sdp, 'answer'));
          await _remoteSet();
        case RtcIceMessage(:final s) when s == name:
          await _candidate(m);
        default:
          break;
      }
    } catch (e) {
      YfLog.warn('rtc', '$name: ${e.runtimeType}');
    }
  }

  @override
  Future<void> stop() async {
    await super.stop();
    _sender = null;
    _track = null;
    _stream = null;
    _sound = null;
  }
}

/// Receives a stream the computer sends: its sound, its screen, or this phone's own voice.
class RtcReceiver extends _Link {
  RtcReceiver(super.wire, super.name, {this.onStream});

  /// The picture or sound that came. Null when it went away.
  final void Function(MediaStream? stream)? onStream;

  /// Waits for the computer's offer.
  Future<void> start() async {
    if (!_closed) return;
    _closed = false;
    _sub = _wire.signals.listen((m) => unawaited(_onSignal(m)));
  }

  @override
  void _broken() {
    onStream?.call(null);
    // The computer sees the same and offers again.
  }

  Future<void> _onSignal(WireMessage m) async {
    try {
      switch (m) {
        case RtcOfferMessage(:final s, :final sdp) when s == name:
          _of = offerId(sdp);
          final early = List.of(_early);
          await _drop();
          if (_closed) return;
          final pc = await _open();
          _early.addAll(early);
          pc.onTrack = (e) {
            if (_pc == pc && e.streams.isNotEmpty) onStream?.call(e.streams.first);
          };
          pc.onDataChannel = _useData;
          await pc.setRemoteDescription(RTCSessionDescription(sdp, 'offer'));
          await _remoteSet();
          final answer = await pc.createAnswer(const {});
          final own = wantStereo(answer.sdp ?? '');
          await pc.setLocalDescription(RTCSessionDescription(own, answer.type));
          if (_pc == pc && !_closed) _wire.sendSignal(RtcAnswerMessage(s: name, sdp: own, of: _of));
        case RtcIceMessage(:final s) when s == name:
          await _candidate(m);
        case RtcCloseMessage(:final s, :final of) when s == name && _mine(of):
          onStream?.call(null);
          await _drop();
        default:
          break;
      }
    } catch (e) {
      YfLog.warn('rtc', '$name: ${e.runtimeType}');
    }
  }

  /// How many pictures a second arrive, once the system knows.
  Future<int?> videoFps() async {
    try {
      for (final r in await _pc?.getStats() ?? const <StatsReport>[]) {
        if (r.type == 'inbound-rtp' && r.values['kind'] == 'video') {
          return (r.values['framesPerSecond'] as num?)?.round();
        }
      }
    } catch (_) {}
    return null;
  }

  @override
  Future<void> stop() async {
    if (!_closed) onStream?.call(null);
    await super.stop();
  }
}
