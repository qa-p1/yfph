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
import 'package:yfph/core/models.dart';
import 'package:yfph/core/role_driver.dart';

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
class RealCore implements CoreApi {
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
  bool _wasConnected = false;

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
        final connectedNow = merged.devices.any((d) => d.link == LinkStatus.connected);
        if (_wasConnected && !connectedNow) {
          unawaited(_driverHost.onLinkLost());
        } else if (!_wasConnected && connectedNow) {
          unawaited(_driverHost.onLinkRestored());
        }
        _wasConnected = connectedNow;
        _syncRemoteRoleChanges(merged);
        _emitState(merged);
      case EventPush(:final event):
        _eventController.add(event);
      case LevelsPush(:final role, :final values):
        _levelControllers[role]?.add(values);
      case CommandAckPush():
      case CommandErrorPush():
      case UnknownPush():
        break;
    }
  }

  void _syncRemoteRoleChanges(CoreState next) {
    final nextRoles = next.roles[next.me.id] ?? const <RoleId, RoleStatus>{};
    final prevRoles = _state.roles[_state.me.id] ?? const <RoleId, RoleStatus>{};
    for (final entry in nextRoles.entries) {
      final role = entry.key;
      final desired = entry.value;
      final prev = prevRoles[role];
      if (_driverHost.driverFor(role) == null) continue;
      if (desired.run == RoleRun.starting && (prev == null || prev.run == RoleRun.off)) {
        unawaited(_runLocalStart(next.me.id, role, desired.settings, fromRemote: true));
      } else if (desired.run == RoleRun.off && prev != null && prev.run != RoleRun.off) {
        unawaited(_driverHost.stop(role));
      }
    }
  }

  Future<void> _runLocalStart(
    String deviceId,
    RoleId role,
    Map<String, Object?> settings, {
    required bool fromRemote,
  }) async {
    final result = await _driverHost.start(role, settings, fromRemote: fromRemote);
    await _reportRoleResult(deviceId, role, result);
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

    // Coordinate local RoleDrivers for StartRole / ChangeRole / StopRole / StopAll.
    switch (c) {
      case StartRole(:final phoneId, :final role, :final settings)
          when phoneId == _state.me.id && _driverHost.driverFor(role) != null:
        final res = await _driverHost.start(role, settings);
        await _sendCommand(c);
        await _reportRoleResult(phoneId, role, res);
        if (res.problem != null) throw res.problem!;
        return;
      case ChangeRole(:final phoneId, :final role, :final settings)
          when phoneId == _state.me.id && _driverHost.driverFor(role) != null:
        final res = await _driverHost.change(role, settings);
        await _sendCommand(c);
        if (res.problem != null) throw res.problem!;
        return;
      case StopRole(:final phoneId, :final role)
          when phoneId == _state.me.id && _driverHost.driverFor(role) != null:
        await _driverHost.stop(role);
        await _sendCommand(c);
        return;
      case StopAll():
        await _driverHost.stopAll();
        await _sendCommand(c);
        return;
      default:
        await _sendCommand(c);
    }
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
    unawaited(_transport.send(jsonEncode({'input': e.toWire().toJson()})).catchError((_) {}));
  }

  @override
  Future<void> dispose() async {
    if (_disposed) return;
    _disposed = true;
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
