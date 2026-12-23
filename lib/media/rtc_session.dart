import 'dart:async';

import 'package:flutter_webrtc/flutter_webrtc.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/log.dart';
import 'package:yfph/core/models.dart';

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

/// Callback used to deliver outbound `rtc.*` signaling messages over the encrypted link.
typedef RtcSignalDispatch = void Function(WireMessage signal);

/// Sends one WebRTC media track (`cam`, `mic`, `pcsound`, `screen`, `phone`) directly over LAN
/// with empty `iceServers`, H.264->VP8 preference, early ICE buffering, and automatic ICE restart (M3).
class RtcSender {
  RtcSender(this._core, this.stream, {this.onSignal});

  final CoreApi _core;
  final String stream;
  final RtcSignalDispatch? onSignal;

  RTCPeerConnection? _pc;
  RTCRtpSender? _sender;
  StreamSubscription<CoreEvent>? _sub;
  final List<RTCIceCandidate> _pendingIce = [];
  bool _remoteDescriptionSet = false;
  bool _closed = false;

  /// Starts sending [track] with [maxBitrate] bps, creating a direct-LAN offer (`iceServers: []`).
  Future<void> start(MediaStreamTrack track, {required int maxBitrate}) async {
    await stop();
    _closed = false;
    _remoteDescriptionSet = false;
    _pendingIce.clear();

    final pc = await createPeerConnection(const <String, Object?>{
      'iceServers': <Object?>[],
      'sdpSemantics': 'unified-plan',
    });
    _pc = pc;

    pc.onIceCandidate = (cand) {
      if (_closed || cand.candidate == null) return;
      _emitSignal(
        RtcIceMessage(s: stream, c: cand.candidate!, mid: cand.sdpMid, line: cand.sdpMLineIndex),
      );
    };

    pc.onIceConnectionState = (state) {
      if (_closed) return;
      if (state == RTCIceConnectionState.RTCIceConnectionStateFailed ||
          state == RTCIceConnectionState.RTCIceConnectionStateDisconnected) {
        unawaited(_restartIce());
      }
    };

    final mediaStream = await createLocalMediaStream('yfph_$stream');
    await mediaStream.addTrack(track);
    final sender = await pc.addTrack(track, mediaStream);
    _sender = sender;

    try {
      final params = sender.parameters;
      if (params.encodings != null && params.encodings!.isNotEmpty) {
        params.encodings!.first.maxBitrate = maxBitrate;
        await sender.setParameters(params);
      }
    } catch (e) {
      YfLog.warn('rtc', 'could not set maxBitrate on $stream: $e');
    }

    _sub = _core.events.listen(_onCoreEvent);

    await _sendOffer(iceRestart: false);
  }

  /// Replaces the outgoing track cleanly (e.g., lens switch) without renegotiating the session.
  Future<void> replace(MediaStreamTrack track) async {
    if (_closed || _sender == null) return;
    await _sender!.replaceTrack(track);
  }

  Future<void> _restartIce() async {
    if (_closed || _pc == null) return;
    try {
      await _sendOffer(iceRestart: true);
    } catch (e) {
      YfLog.warn('rtc', 'ICE restart failed on $stream: $e');
    }
  }

  Future<void> _sendOffer({required bool iceRestart}) async {
    final pc = _pc;
    if (pc == null || _closed) return;
    final offer = await pc.createOffer(<String, Object?>{
      'iceRestart': iceRestart,
      'offerToReceiveAudio': false,
      'offerToReceiveVideo': false,
    });
    final munged = RTCSessionDescription(preferH264ThenVp8(offer.sdp ?? ''), offer.type);
    await pc.setLocalDescription(munged);
    _emitSignal(RtcOfferMessage(s: stream, sdp: munged.sdp ?? ''));
  }

  Future<void> _onCoreEvent(CoreEvent ev) async {
    if (_closed || ev is! RtcSignalEvent) return;
    final msg = ev.message;
    final pc = _pc;
    if (pc == null) return;

    if (msg is RtcAnswerMessage && msg.s == stream) {
      await pc.setRemoteDescription(RTCSessionDescription(msg.sdp, 'answer'));
      _remoteDescriptionSet = true;
      for (final ice in _pendingIce) {
        await pc.addCandidate(ice);
      }
      _pendingIce.clear();
    } else if (msg is RtcIceMessage && msg.s == stream) {
      final cand = RTCIceCandidate(msg.c, msg.mid, msg.line);
      if (_remoteDescriptionSet) {
        await pc.addCandidate(cand);
      } else {
        _pendingIce.add(cand);
      }
    } else if (msg is RtcCloseMessage && msg.s == stream) {
      await stop();
    }
  }

  void _emitSignal(WireMessage msg) {
    onSignal?.call(msg);
  }

  /// Closes the peer connection, drops queued candidates, and notifies the receiver.
  Future<void> stop() async {
    if (_closed && _pc == null) return;
    _closed = true;
    await _sub?.cancel();
    _sub = null;
    _pendingIce.clear();
    _remoteDescriptionSet = false;
    final pc = _pc;
    _pc = null;
    _sender = null;
    if (pc != null) {
      _emitSignal(RtcCloseMessage(s: stream));
      try {
        await pc.close();
        await pc.dispose();
      } catch (_) {}
    }
  }
}
