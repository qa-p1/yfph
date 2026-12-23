import 'dart:async';
import 'dart:convert';
import 'dart:math';

import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:yfph/core/bridge/api.dart' as frb;
import 'package:yfph/core/bridge/frb_generated.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/decoder.dart';
import 'package:yfph/core/discovery.dart';
import 'package:yfph/core/log.dart';
import 'package:yfph/core/input_roles.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/role_driver.dart';
import 'package:yfph/core/rtc_wire.dart';

/// Abstraction over `flutter_rust_bridge` so [RealCore] is 100% unit-testable without native libs.
abstract interface class BridgeTransport {
  Future<void> init();
  Stream<String> start(String configJson);
  Future<void> send(String messageJson);
  Future<void> stop();
}

/// Production [BridgeTransport] backed by `rust/bridge`.
class FrbBridgeTransport implements BridgeTransport {
  bool _initialized = false;

  @override
  Future<void> init() async {
    if (_initialized) return;
    await YfphBridge.init();
    _initialized = true;
  }

  @override
  Stream<String> start(String configJson) => frb.start(config: configJson);

  @override
  Future<void> send(String messageJson) => frb.send(message: messageJson);

  @override
  Future<void> stop() => frb.stop();
}

/// Phone-side [CoreApi] backed by `rust/bridge` + `bonsoir` discovery + local [RoleDriver]s (L4/L5).
class RealCore implements CoreApi, RtcWire {
  RealCore({
    required this.dataDir,
    required this.deviceName,
    required this.deviceKind,
    required this.capabilities,
    BridgeTransport? transport,
    this.discoveryStream,
    RoleDriverHost? driverHost,
    this.initialKeyBase64,
    this.askBeforeTrust = false,
  }) : _transport = transport ?? FrbBridgeTransport(),
       _driverHost = driverHost ?? RoleDriverHost(deviceKind: deviceKind) {
    _state = CoreState(
      me: Device(
        id: 'local',
        name: deviceName,
        kind: deviceKind,
        link: LinkStatus.off,
        active: true,
        can: capabilities,
      ),
    );
  }

  final String dataDir;
  final String deviceName;
  final DeviceKind deviceKind;
  final Set<RoleId> capabilities;
  final BridgeTransport _transport;
  final Stream<List<FoundDevice>>? discoveryStream;
  final RoleDriverHost _driverHost;
  final String? initialKeyBase64;
  final bool askBeforeTrust;

  final _decoder = const CoreDecoder();
  final _stateController = StreamController<CoreState>.broadcast();
  final _eventController = StreamController<CoreEvent>.broadcast();
  final Map<RoleId, StreamController<List<double>>> _levelControllers = {};
  final Map<String, StreamController<PreviewFrame>> _previewControllers = {};

  late CoreState _state;
  StreamSubscription<String>? _bridgeSub;
  StreamSubscription<List<FoundDevice>>? _discoverySub;
  bool _disposed = false;

  /// The computer this phone's camera, mic and sound are for.
  String _roleComputer = '';

  /// Starts that a page waits for, to show what went wrong.
  final Map<RoleId, Completer<RoleStatus>> _starting = {};

  /// How to know that the app is open, and how to ask for it when a computer wants something that
  /// Android only starts then.
  void watchForeground(bool Function() open, Future<void> Function(RoleId role) ask) => _driverHost
    ..isAppForeground = open
    ..onAndroidBackgroundPrompt = ask;

  /// Takes touches, clicks and keys while this phone is a Bluetooth keyboard. Null sends them to
  /// the computer.
  void Function(InputEvent e)? inputElsewhere;

  /// Registers a local hardware/media [RoleDriver] (L5).
  void addDriver(RoleDriver driver) => _driverHost.addDriver(driver);

  /// Initializes the Rust bridge, loads/creates the phone identity key in secure storage,
  /// and begins listening for state pushes and local-network computers.
  Future<void> start() async {
    await _transport.init();
    final keyB64 = initialKeyBase64 ?? await _loadOrCreatePhoneKey();
    final cfg = jsonEncode({
      'dir': dataDir,
      'name': deviceName,
      'kind': deviceKind.wire,
      'can': [for (final r in capabilities) r.wire],
      'key': ?keyB64,
      'ask': askBeforeTrust,
    });

    _bridgeSub = _transport
        .start(cfg)
        .listen(
          _onBridgePush,
          onError: (Object err) {
            YfLog.error('real_core', 'bridge stream error');
            _emitState(_state.copyWith(problem: _decoder.decodeFailure(err.toString())));
          },
        );

    final disc = discoveryStream ?? browse();
    _discoverySub = disc.listen((found) {
      if (!_disposed) {
        _emitState(_state.copyWith(found: found));
        // A known computer may be back, or have a new address.
        unawaited(
          _transport
              .send(jsonEncode({'t': 'device.seen', 'devices': found}))
              .catchError((Object _) {}),
        );
      }
    });
  }

  Future<String?> _loadOrCreatePhoneKey() async {
    try {
      const storage = FlutterSecureStorage();
      const storageKey = 'yfph_identity_key_v1';
      final existing = await storage.read(key: storageKey);
      if (existing != null && existing.isNotEmpty) return existing;
      final rng = Random.secure();
      final bytes = List<int>.generate(32, (_) => rng.nextInt(256));
      final encoded = base64UrlEncode(bytes).replaceAll('=', '');
      await storage.write(key: storageKey, value: encoded);
      return encoded;
    } catch (_) {
      // Fallback: Rust bridge generates and persists its own identity.key in dataDir.
      return null;
    }
  }

  void _onBridgePush(String raw) {
    if (_disposed) return;
    final push = _decoder.decodePush(raw);
    switch (push) {
      case StatePush(:final state):
        // Preserve locally discovered devices while accepting authoritative Rust state.
        final merged = state.copyWith(found: _state.found);
        _emitState(merged);
      case EventPush(:final event):
        _eventController.add(event);
      case LevelsPush(:final role, :final values):
        _levelControllers[role]?.add(values);
      case LocalPush():
        unawaited(_onLocal(push));
      case CommandAckPush():
      case CommandErrorPush():
      case UnknownPush():
        break;
    }
  }

  /// The Rust core decides, this phone's hardware follows, and tells how it went.
  Future<void> _onLocal(LocalPush p) async {
    switch (p.what) {
      case 'start':
        _roleComputer = p.deviceId;
        final asked = _starting.remove(p.role);
        final got = await _driverHost.start(p.role, p.settings, fromRemote: asked == null);
        await _reportRoleResult(p.deviceId, p.role, got);
        asked?.complete(got);
      case 'change':
        final got = await _driverHost.change(p.role, p.settings);
        if (got.problem != null) await _reportRoleResult(p.deviceId, p.role, got);
      case 'stop':
        await _driverHost.stop(p.role);
    }
  }

  Future<void> _reportRoleResult(String deviceId, RoleId role, RoleStatus status) async {
    try {
      await _transport.send(
        jsonEncode({
          'role_result': {
            'device_id': deviceId,
            'role': role.wire,
            'run': status.run.wire,
            if (status.usedBy != null) 'used_by': status.usedBy,
            if (status.problem != null) 'error': status.problem!.toJson(),
          },
        }),
      );
    } catch (_) {}
  }

  /// Stops the hardware of a role for now and says why. The role stays, and [resumeRole] goes on.
  Future<void> pauseRole(RoleId role, String why) async {
    final now = _driverHost.statusOf(role);
    await _driverHost.stop(role);
    await _reportRoleResult(
      _roleComputer,
      role,
      RoleStatus(
        run: RoleRun.paused,
        settings: now.settings,
        problem: AppFailure(FailureCode.inUse, why),
      ),
    );
  }

  Future<void> resumeRole(RoleId role) async {
    final st = _state.roles[_state.me.id]?[role];
    if (st == null || st.run != RoleRun.paused) return;
    try {
      await run(StartRole(_state.me.id, role, st.settings));
    } on AppFailure {
      // The page shows it.
    }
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
    final ctrl = _levelControllers.putIfAbsent(role, StreamController<List<double>>.broadcast);
    return ctrl.stream;
  }

  @override
  Stream<PreviewFrame> preview(String deviceId) {
    final ctrl = _previewControllers.putIfAbsent(
      deviceId,
      StreamController<PreviewFrame>.broadcast,
    );
    return ctrl.stream;
  }

  @override
  Future<void> run(Command c) async {
    if (_disposed) return;

    if (c is! StartRole || c.phoneId != _state.me.id) return _sendCommand(c);
    final done = _starting[c.role] = Completer<RoleStatus>();
    await _sendCommand(c);
    final got = await done.future.timeout(
      const Duration(seconds: 12),
      onTimeout: () => throw AppFailure.fromCode(FailureCode.linkLost),
    );
    if (got.run == RoleRun.failed && got.problem != null) throw got.problem!;
  }

  Future<void> _sendCommand(Command c) async {
    try {
      await _transport.send(jsonEncode(c.toJson()));
    } on AppFailure {
      rethrow;
    } catch (err) {
      throw _decoder.decodeFailure(err.toString());
    }
  }

  @override
  Stream<WireMessage> get signals => events
      .where((e) => e is RtcSignalEvent && e.deviceId == _roleComputer)
      .map((e) => (e as RtcSignalEvent).message);

  @override
  void sendSignal(WireMessage signal) => unawaited(sendRtc(_roleComputer, signal));

  /// Sends a WebRTC signalling message through the encrypted link.
  Future<void> sendRtc(String deviceId, WireMessage msg) async {
    if (_disposed) return;
    try {
      await _transport.send(
        jsonEncode({
          'rtc': {'device_id': deviceId, 'msg': msg.toJson()},
        }),
      );
    } catch (_) {}
  }

  /// Reports battery/charging/thermal telemetry to the connected computer.
  Future<void> reportPhoneHealth({
    required int battery,
    required bool charging,
    required bool hot,
  }) async {
    if (_disposed) return;
    try {
      await _transport.send(
        jsonEncode({
          'phone': {'battery': battery, 'charging': charging, 'hot': hot},
        }),
      );
    } catch (_) {}
  }

  @override
  void input(InputEvent e) {
    if (_disposed) return;
    final other = inputElsewhere;
    if (other != null) return other(e);
    _inputs.add(e);
  }

  late final _inputs = InputRoles(
    now: () => _state,
    start: (r) => run(StartRole(_state.me.id, r, const {})),
    stop: (r) => run(StopRole(_state.me.id, r)),
    send: (e) =>
        unawaited(_transport.send(jsonEncode({'input': e.toWire().toJson()})).catchError((_) {})),
  );

  @override
  Future<void> dispose() async {
    if (_disposed) return;
    _disposed = true;
    _inputs.dispose();
    await _driverHost.stopAll();
    await _discoverySub?.cancel();
    await _bridgeSub?.cancel();
    await _transport.stop();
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
