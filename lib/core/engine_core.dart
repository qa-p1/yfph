import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/decoder.dart';
import 'package:yfph/core/log.dart';
import 'package:yfph/core/models.dart';

/// Reads `engine.json` produced by `yfph-engine`.
class EngineEndpoint {
  const EngineEndpoint({required this.port, required this.token, required this.pid});

  final int port;
  final String token;
  final int pid;

  static EngineEndpoint? tryRead(File file) {
    if (!file.existsSync()) return null;
    try {
      final raw = jsonDecode(file.readAsStringSync());
      if (raw is! Map) return null;
      final port = (raw['port'] as num?)?.toInt();
      final token = raw['token'] as String?;
      final pid = (raw['pid'] as num?)?.toInt() ?? 0;
      if (port == null || port <= 0 || token == null || token.isEmpty) return null;
      return EngineEndpoint(port: port, token: token, pid: pid);
    } catch (_) {
      return null;
    }
  }
}

/// Computer-side [CoreApi] communicating with `yfph-engine` over authenticated loopback TCP (L4).
///
/// Protocol framing (`docs/architecture.md`):
/// - Header: 4 bytes big-endian `body_len`, 1 byte `kind` (`0` = JSON, `1` = preview RGBA), then body.
/// - First frame sent by client is `{"token": "<token>"}`.
/// - Auto-restarts the engine on unexpected exit up to 3 times per minute; the 4th crash sets `engine_down`.
class EngineCore implements CoreApi {
  EngineCore({
    required this.dataDir,
    required this.engineExecutable,
    required DeviceKind deviceKind,
    this.startupTimeout = const Duration(seconds: 5),
    this.maxRestartsPerMinute = 3,
    Future<Process> Function(String exe, List<String> args, Map<String, String> env)?
    processStarter,
    DateTime Function()? clock,
  }) : _processStarter = processStarter ?? _defaultStartProcess,
       _clock = clock ?? DateTime.now {
    _state = CoreState(
      me: Device(
        id: 'local',
        name: Platform.localHostname,
        kind: deviceKind,
        link: LinkStatus.off,
        active: true,
      ),
    );
  }

  final Directory dataDir;
  final String engineExecutable;
  final Duration startupTimeout;
  final int maxRestartsPerMinute;
  final Future<Process> Function(String exe, List<String> args, Map<String, String> env)
  _processStarter;
  final DateTime Function() _clock;

  final _decoder = const CoreDecoder();
  final _stateController = StreamController<CoreState>.broadcast();
  final _eventController = StreamController<CoreEvent>.broadcast();
  final Map<RoleId, StreamController<List<double>>> _levelControllers = {};
  final Map<String, StreamController<PreviewFrame>> _previewControllers = {};
  final Map<int, Completer<void>> _pending = {};
  final List<DateTime> _crashTimes = [];
  final Set<String> _watchedPreviews = {};
  final Set<RoleId> _watchedLevels = {};

  late CoreState _state;
  Socket? _socket;
  StreamSubscription<Uint8List>? _socketSub;
  Process? _engineProcess;
  int _nextId = 1;
  bool _disposed = false;
  bool _quitting = false;
  bool _restarting = false;
  final BytesBuilder _rxBuffer = BytesBuilder(copy: false);

  File get _engineJsonFile => File('${dataDir.path}/engine.json');

  static Future<Process> _defaultStartProcess(
    String exe,
    List<String> args,
    Map<String, String> env,
  ) => Process.start(exe, args, environment: env);

  /// Connects to an already-running engine or spawns a fresh one, waiting up to [startupTimeout].
  Future<void> start() async {
    await dataDir.create(recursive: true);
    final existing = EngineEndpoint.tryRead(_engineJsonFile);
    if (existing != null && await _tryConnect(existing)) {
      return;
    }
    await _spawnAndConnect();
  }

  Future<void> _spawnAndConnect() async {
    try {
      if (_engineJsonFile.existsSync()) {
        _engineJsonFile.deleteSync();
      }
    } catch (_) {}

    try {
      _engineProcess = await _processStarter(
        engineExecutable,
        ['serve', '--dir', dataDir.path],
        {...Platform.environment, 'YFPH_DIR': dataDir.path},
      );
      unawaited(
        _engineProcess!.exitCode.then((code) {
          if (!_disposed && !_quitting) {
            YfLog.warn('engine_core', 'yfph-engine exited unexpectedly (code $code)');
            unawaited(_handleDisconnect());
          }
        }),
      );
    } catch (err) {
      YfLog.error('engine_core', 'failed to spawn yfph-engine: $err');
      final fail = AppFailure.fromCode(FailureCode.engineDown);
      _emitState(_state.copyWith(problem: fail));
      throw fail;
    }

    final deadline = _clock().add(startupTimeout);
    while (_clock().isBefore(deadline) && !_disposed) {
      final ep = EngineEndpoint.tryRead(_engineJsonFile);
      if (ep != null && await _tryConnect(ep)) {
        _emitState(_state.copyWith(clearProblem: true));
        return;
      }
      await Future<void>.delayed(const Duration(milliseconds: 50));
    }

    final fail = AppFailure.fromCode(FailureCode.engineDown);
    _emitState(_state.copyWith(problem: fail));
    throw fail;
  }

  Future<bool> _tryConnect(EngineEndpoint ep) async {
    try {
      final sock = await Socket.connect(
        InternetAddress.loopbackIPv4,
        ep.port,
        timeout: const Duration(seconds: 2),
      );
      sock.setOption(SocketOption.tcpNoDelay, true);
      _socket = sock;
      _rxBuffer.clear();
      _sendFrame(0, utf8.encode(jsonEncode({'token': ep.token})));

      final initialReady = Completer<bool>();
      _socketSub = sock.listen(
        (chunk) {
          _onSocketData(chunk);
          if (!initialReady.isCompleted) initialReady.complete(true);
        },
        onError: (_) {
          if (!initialReady.isCompleted) initialReady.complete(false);
          unawaited(_handleDisconnect());
        },
        onDone: () {
          if (!initialReady.isCompleted) initialReady.complete(false);
          unawaited(_handleDisconnect());
        },
      );

      final ok = await initialReady.future.timeout(
        const Duration(seconds: 2),
        onTimeout: () => false,
      );
      if (!ok) {
        await _closeSocket();
        return false;
      }
      if (_watchedPreviews.isNotEmpty || _watchedLevels.isNotEmpty) {
        _sendWatch();
      }
      return true;
    } catch (_) {
      return false;
    }
  }

  Future<void> _closeSocket() async {
    await _socketSub?.cancel();
    _socketSub = null;
    try {
      _socket?.destroy();
    } catch (_) {}
    _socket = null;
  }

  Future<void> _handleDisconnect() async {
    if (_disposed || _quitting || _restarting) return;
    _restarting = true;
    try {
      await _closeSocket();
      for (final c in _pending.values) {
        if (!c.isCompleted) {
          c.completeError(AppFailure.fromCode(FailureCode.engineDown));
        }
      }
      _pending.clear();

      final now = _clock();
      _crashTimes.removeWhere((t) => now.difference(t) > const Duration(minutes: 1));
      _crashTimes.add(now);

      if (_crashTimes.length > maxRestartsPerMinute) {
        YfLog.error('engine_core', 'engine crashed ${_crashTimes.length} times in a minute');
        _emitState(_state.copyWith(problem: AppFailure.fromCode(FailureCode.engineDown)));
        return;
      }

      _eventController.add(const ToastEvent(code: 'restarting', message: 'yfph is restarting'));
      try {
        await _spawnAndConnect();
      } catch (_) {
        // Problem already recorded on state.
      }
    } finally {
      _restarting = false;
    }
  }

  void _onSocketData(Uint8List chunk) {
    _rxBuffer.add(chunk);
    var bytes = _rxBuffer.takeBytes();
    var offset = 0;

    while (bytes.length - offset >= 5) {
      final header = ByteData.sublistView(bytes, offset, offset + 5);
      final bodyLen = header.getUint32(0, Endian.big);
      final kind = header.getUint8(4);
      if (bodyLen > 16 * 1024 * 1024) {
        unawaited(_handleDisconnect());
        return;
      }
      if (bytes.length - offset < 5 + bodyLen) break;
      final body = Uint8List.sublistView(bytes, offset + 5, offset + 5 + bodyLen);
      offset += 5 + bodyLen;
      _handleFrame(kind, body);
    }

    if (offset < bytes.length) {
      _rxBuffer.add(Uint8List.sublistView(bytes, offset));
    }
  }

  void _handleFrame(int kind, Uint8List body) {
    if (_disposed) return;
    if (kind == 1) {
      final frame = _decoder.decodePreview(body);
      if (frame != null) {
        _previewControllers[frame.deviceId]?.add(frame);
      }
      return;
    }
    if (kind != 0) return;

    final push = _decoder.decodePush(utf8.decode(body));
    switch (push) {
      case StatePush(:final state):
        _emitState(state);
      case EventPush(:final event):
        _eventController.add(event);
      case LevelsPush(:final role, :final values):
        _levelControllers[role]?.add(values);
      case CommandAckPush(:final id):
        final c = _pending.remove(id);
        if (c != null && !c.isCompleted) c.complete();
      case CommandErrorPush(:final id, :final failure):
        final c = _pending.remove(id);
        if (c != null && !c.isCompleted) c.completeError(failure);
      case LocalPush():
      case UnknownPush():
        break;
    }
  }

  void _sendFrame(int kind, List<int> body) {
    final sock = _socket;
    if (sock == null) return;
    final header = ByteData(5)
      ..setUint32(0, body.length, Endian.big)
      ..setUint8(4, kind);
    sock.add(header.buffer.asUint8List());
    sock.add(body);
  }

  void _sendWatch() {
    _sendFrame(
      0,
      utf8.encode(
        jsonEncode({
          'watch': {
            'preview': _watchedPreviews.toList(),
            'levels': [for (final r in _watchedLevels) r.wire],
          },
        }),
      ),
    );
  }

  void _emitState(CoreState next) {
    _state = next;
    if (!_stateController.isClosed) {
      _stateController.add(next);
    }
  }

  @override
  CoreState get now => _state;

  @override
  Stream<CoreState> get states async* {
    yield _state;
    yield* _stateController.stream;
  }

  @override
  Stream<CoreEvent> get events => _eventController.stream;

  @override
  Stream<List<double>> levels(RoleId role) {
    return _levelControllers.putIfAbsent(role, () {
      late final StreamController<List<double>> ctrl;
      ctrl = StreamController<List<double>>.broadcast(
        onListen: () {
          _watchedLevels.add(role);
          _sendWatch();
        },
        onCancel: () {
          _watchedLevels.remove(role);
          _sendWatch();
        },
      );
      return ctrl;
    }).stream;
  }

  @override
  Stream<PreviewFrame> preview(String deviceId) {
    return _previewControllers.putIfAbsent(deviceId, () {
      late final StreamController<PreviewFrame> ctrl;
      ctrl = StreamController<PreviewFrame>.broadcast(
        onListen: () {
          _watchedPreviews.add(deviceId);
          _sendWatch();
        },
        onCancel: () {
          _watchedPreviews.remove(deviceId);
          _sendWatch();
        },
      );
      return ctrl;
    }).stream;
  }

  @override
  Future<void> run(Command c) async {
    if (_disposed) return;
    if (c is Quit) _quitting = true;
    if (_socket == null) {
      throw AppFailure.fromCode(FailureCode.engineDown);
    }
    final id = _nextId++;
    final completer = Completer<void>();
    _pending[id] = completer;
    _sendFrame(0, utf8.encode(jsonEncode({'id': id, 'cmd': c.toJson()})));
    return completer.future.timeout(
      const Duration(seconds: 15),
      onTimeout: () {
        _pending.remove(id);
        throw AppFailure.fromCode(FailureCode.linkLost);
      },
    );
  }

  @override
  void input(InputEvent e) {
    if (_disposed || _socket == null) return;
    _sendFrame(0, utf8.encode(jsonEncode({'input': e.toWire().toJson()})));
  }

  /// Sends a WebRTC signalling message to a connected phone via the engine.
  void sendRtc(String deviceId, WireMessage msg) {
    if (_disposed || _socket == null) return;
    _sendFrame(
      0,
      utf8.encode(
        jsonEncode({
          'rtc': {'device_id': deviceId, 'msg': msg.toJson()},
        }),
      ),
    );
  }

  @override
  Future<void> dispose() async {
    if (_disposed) return;
    _disposed = true;
    _quitting = true;
    await _closeSocket();
    for (final c in _pending.values) {
      if (!c.isCompleted) c.complete();
    }
    _pending.clear();
    await _stateController.close();
    await _eventController.close();
    for (final c in _levelControllers.values) {
      await c.close();
    }
    for (final c in _previewControllers.values) {
      await c.close();
    }
  }
}
