import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/decoder.dart';
import 'package:yfph/core/discovery.dart';
import 'package:yfph/core/engine_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/real_core.dart';
import 'package:yfph/core/role_driver.dart';
import 'package:yfph/core/talk.dart';

class _FakeBridge implements BridgeTransport {
  final StreamController<String> _pushes = StreamController<String>.broadcast();
  final List<String> sent = [];
  bool stopped = false;

  void push(Map<String, Object?> obj) => _pushes.add(jsonEncode(obj));

  @override
  Future<void> init() async {}

  @override
  Stream<String> start(String configJson) => _pushes.stream;

  @override
  Future<void> send(String messageJson) async => sent.add(messageJson);

  @override
  Future<void> stop() async {
    stopped = true;
    await _pushes.close();
  }
}

class _TestDriver implements RoleDriver {
  _TestDriver(this.role, {this.failWith});

  @override
  final RoleId role;
  AppFailure? failWith;
  int starts = 0;
  int changes = 0;
  int stops = 0;
  Completer<void>? gate;

  @override
  Future<void> start(Map<String, Object?> settings) async {
    starts++;
    if (gate != null) await gate!.future;
    if (failWith != null) throw failWith!;
  }

  @override
  Future<void> change(Map<String, Object?> settings) async {
    changes++;
  }

  @override
  Future<void> stop() async {
    stops++;
  }
}

void main() {
  group('L3 discovery parser', () {
    test('parses valid _yfph._tcp TXT record with optional pairing session', () {
      final dev = parseDiscoveredService(
        serviceName: 'Desk PC',
        host: '192.168.1.42',
        port: 47110,
        attributes: const {
          'v': '1',
          'id': 'pc-1',
          'name': 'Desk PC',
          'kind': 'windows',
          's': 'sess-abc',
        },
      );
      expect(dev, isNotNull);
      expect(dev!.id, 'pc-1');
      expect(dev.kind, DeviceKind.windows);
      expect(dev.addresses, ['192.168.1.42']);
      expect(dev.session, 'sess-abc');
    });

    test('ignores incompatible major versions or missing id/host', () {
      expect(
        parseDiscoveredService(
          serviceName: 'Old',
          host: '10.0.0.2',
          port: 47110,
          attributes: const {'v': '2', 'id': 'x'},
        ),
        isNull,
      );
      expect(
        parseDiscoveredService(
          serviceName: 'NoId',
          host: '10.0.0.2',
          port: 47110,
          attributes: const {'v': '1'},
        ),
        isNull,
      );
    });
  });

  group('L4 CoreDecoder', () {
    const decoder = CoreDecoder();

    test('decodes every F2 message and command fixture in test/fixtures', () {
      final dir = Directory('test/fixtures');
      final msgFiles = dir
          .listSync()
          .whereType<File>()
          .where((f) => f.path.endsWith('.json') && f.uri.pathSegments.last.startsWith('msg_'))
          .toList();
      final cmdFiles = dir
          .listSync()
          .whereType<File>()
          .where((f) => f.path.endsWith('.json') && f.uri.pathSegments.last.startsWith('cmd_'))
          .toList();

      expect(msgFiles.length, greaterThanOrEqualTo(30));
      expect(cmdFiles.length, greaterThanOrEqualTo(20));

      for (final f in msgFiles) {
        final decoded = decoder.decodeWireMessage(f.readAsStringSync());
        expect(decoded, isNot(isA<UnknownMessage>()), reason: f.path);
      }
      for (final f in cmdFiles) {
        final decoded = decoder.decodeCommand(f.readAsStringSync());
        expect(decoded, isNot(isA<UnknownCommand>()), reason: f.path);
      }
    });

    test('decodes push envelopes and binary preview frames', () {
      expect(decoder.decodePush('{"id":7,"ok":true}'), isA<CommandAckPush>());
      final err = decoder.decodePush(
        '{"id":8,"error":{"code":"wrong_code","message":"That code did not match."}}',
      );
      expect(err, isA<CommandErrorPush>());
      expect((err as CommandErrorPush).failure.code, FailureCode.wrongCode);

      final lvl = decoder.decodePush('{"levels":{"role":"mic","v":[0.2,0.5]}}');
      expect(lvl, isA<LevelsPush>());
      expect((lvl as LevelsPush).values, [0.2, 0.5]);

      // Build valid Kind-1 preview frame: 2x1 RGBA
      final idBytes = utf8.encode('phone-1');
      final payload = BytesBuilder()
        ..addByte(idBytes.length)
        ..add(idBytes)
        ..add([0, 2, 0, 1]) // 2x1 BE
        ..add(Uint8List(8));
      final frame = decoder.decodePreview(payload.toBytes());
      expect(frame, isNotNull);
      expect(frame!.deviceId, 'phone-1');
      expect(frame.width, 2);
      expect(frame.height, 1);
      expect(frame.rgba.length, 8);
    });
  });

  group('L4 EngineCore real IPC and crash restart guard', () {
    test('connects to live yfph-engine, receives state within 200ms, restarts on crash, engine_down on 4th', () async {
      final engineBin = File('rust/target/debug/yfph-engine');
      if (!engineBin.existsSync()) {
        // Ensure binary exists (built by cargo test/build)
        final res = Process.runSync('cargo', [
          'build',
          '--manifest-path',
          'rust/Cargo.toml',
          '--bin',
          'yfph-engine',
        ]);
        expect(res.exitCode, 0, reason: res.stderr.toString());
      }

      final tempDir = Directory.systemTemp.createTempSync('yfph_engine_core_test_');
      addTearDown(() {
        try {
          tempDir.deleteSync(recursive: true);
        } catch (_) {}
      });

      final spawned = <Process>[];
      final core = EngineCore(
        dataDir: tempDir,
        engineExecutable: engineBin.path,
        deviceKind: DeviceKind.linux,
        startupTimeout: const Duration(seconds: 5),
        maxRestartsPerMinute: 3,
        processStarter: (exe, args, env) async {
          final p = await Process.start(exe, args, environment: env);
          spawned.add(p);
          return p;
        },
      );
      addTearDown(() async {
        await core.dispose();
        for (final p in spawned) {
          p.kill(ProcessSignal.sigkill);
        }
      });

      await core.start();
      expect(spawned.length, 1);

      // State after ShowPairing command arrives within 200 ms.
      final sw = Stopwatch()..start();
      final offerFuture = core.states.firstWhere((s) => s.offer != null);
      await core.run(const ShowPairing());
      final stateWithOffer = await offerFuture.timeout(const Duration(seconds: 2));
      sw.stop();
      expect(stateWithOffer.offer, isNotNull);
      expect(sw.elapsedMilliseconds, lessThan(200));

      // Kill engine 3 times -> EngineCore automatically restarts each time.
      for (var crash = 1; crash <= 3; crash++) {
        spawned.last.kill(ProcessSignal.sigkill);
        await Future<void>.delayed(const Duration(milliseconds: 250));
        // Wait until a new process spawned and engine.json came back.
        final deadline = DateTime.now().add(const Duration(seconds: 5));
        while (spawned.length < crash + 1 && DateTime.now().isBefore(deadline)) {
          await Future<void>.delayed(const Duration(milliseconds: 50));
        }
        expect(spawned.length, crash + 1, reason: 'restart #$crash should spawn engine');
        // Give new engine a brief moment to accept connection.
        await Future<void>.delayed(const Duration(milliseconds: 250));
      }

      // 4th crash within a minute -> gives FailureCode.engineDown instead of restarting forever.
      final downFuture = core.states.firstWhere((s) => s.problem?.code == FailureCode.engineDown);
      spawned.last.kill(ProcessSignal.sigkill);
      final downState = await downFuture.timeout(const Duration(seconds: 5));
      expect(downState.problem?.code, FailureCode.engineDown);
      expect(spawned.length, 4);
    }, timeout: const Timeout(Duration(minutes: 3)));
  });

  group('L5 RoleDriverHost and RealCore', () {
    test(
      'start/stop, stop during starting ends off, a role without its hardware says so',
      () async {
        final host = RoleDriverHost(startTimeout: const Duration(milliseconds: 200));
        final cam = _TestDriver(RoleId.camera);
        final mic = _TestDriver(RoleId.mic);
        host.addDriver(cam);
        host.addDriver(mic);

        // Start and verify on
        final started = await host.start(RoleId.camera, const {'res': 1080});
        expect(started.run, RoleRun.on);

        // Nothing plays the sound here, so it must not look as if it did.
        final none = await host.start(RoleId.pcSound, const {});
        expect(none.run, RoleRun.failed);
        expect(none.problem?.code, FailureCode.notSupported);
        expect((await host.start(RoleId.keyboard, const {})).run, RoleRun.on);

        // Stop during starting ends off cleanly
        mic.gate = Completer<void>();
        final startingFuture = host.start(RoleId.mic, const {});
        await Future<void>.delayed(Duration.zero);
        expect(host.statusOf(RoleId.mic).run, RoleRun.starting);
        await host.stop(RoleId.mic);
        mic.gate!.complete();
        await startingFuture;
        expect(host.statusOf(RoleId.mic).run, RoleRun.off);

        // StopAll turns every active role off
        await host.stopAll();
        expect(host.statusOf(RoleId.camera).run, RoleRun.off);
      },
    );

    test(
      'throwing driver sets failed with its FailureCode and iOS background start fails cleanly',
      () async {
        final host = RoleDriverHost(deviceKind: DeviceKind.ios, isAppForeground: () => false);
        final broken = _TestDriver(
          RoleId.touchpad,
          failWith: AppFailure.fromCode(FailureCode.noPermission),
        );
        host.addDriver(broken);

        final failRes = await host.start(RoleId.touchpad, const {});
        expect(failRes.run, RoleRun.failed);
        expect(failRes.problem?.code, FailureCode.noPermission);

        final iosBg = await host.start(RoleId.camera, const {}, fromRemote: true);
        expect(iosBg.run, RoleRun.failed);
        expect(iosBg.problem?.message, 'Open yfph on your iPhone');
      },
    );

    test('RealCore integrates BridgeTransport, discovery, and RoleDriver', () async {
      final bridge = _FakeBridge();
      final disc = StreamController<List<FoundDevice>>.broadcast();
      final core = RealCore(
        dataDir: '/tmp/yfph_test',
        deviceName: 'My Phone',
        deviceKind: DeviceKind.android,
        capabilities: const {RoleId.camera, RoleId.mic},
        transport: bridge,
        discoveryStream: disc.stream,
        initialKeyBase64: 'AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA',
      );
      addTearDown(() async {
        await core.dispose();
        await disc.close();
      });

      final cam = _TestDriver(RoleId.camera);
      core.addDriver(cam);
      await core.start();

      // Discovery updates state.found
      disc.add(const [
        FoundDevice(
          id: 'pc-1',
          name: 'Desk PC',
          kind: DeviceKind.windows,
          addresses: ['192.168.1.10'],
          port: 47110,
        ),
      ]);
      await Future<void>.delayed(Duration.zero);
      expect(core.now.found.length, 1);

      Map<String, Object?> local(String what, [Map<String, Object?> settings = const {}]) => {
        'local': {'do': what, 'device_id': 'pc-1', 'role': 'camera', 'settings': settings},
      };

      // A start waits for the camera itself, and tells the core how it went.
      final started = core.run(const StartRole('local', RoleId.camera, {'res': 1080}));
      await Future<void>.delayed(Duration.zero);
      expect(cam.starts, 0, reason: 'the core decides first');
      bridge.push(local('start', const {'res': 1080}));
      await started;
      expect(cam.starts, 1);
      expect(jsonDecode(bridge.sent.last), {
        'role_result': {'device_id': 'pc-1', 'role': 'camera', 'run': 'on'},
      });

      // A start the camera refuses reaches the page that asked.
      bridge.push(local('stop'));
      cam.failWith = AppFailure.fromCode(FailureCode.noPermission);
      final refused = core.run(const StartRole('local', RoleId.camera, {}));
      await Future<void>.delayed(Duration.zero);
      bridge.push(local('start'));
      await expectLater(
        refused,
        throwsA(isA<AppFailure>().having((f) => f.code, 'code', FailureCode.noPermission)),
      );

      // Signals go to the computer that uses the camera, and only its answers count.
      final heard = <WireMessage>[];
      final sub = core.signals.listen(heard.add);
      core.sendSignal(const RtcCloseMessage(s: 'cam'));
      await Future<void>.delayed(Duration.zero);
      expect(jsonDecode(bridge.sent.last), {
        'rtc': {
          'device_id': 'pc-1',
          'msg': {'t': 'rtc.close', 's': 'cam'},
        },
      });
      for (final from in ['pc-1', 'pc-2']) {
        bridge.push({
          'event': {
            't': 'rtc',
            'device_id': from,
            'msg': {'t': 'rtc.answer', 's': 'cam', 'sdp': from},
          },
        });
      }
      await Future<void>.delayed(Duration.zero);
      expect(heard, const [RtcAnswerMessage(s: 'cam', sdp: 'pc-1')]);
      await sub.cancel();

      // Questions to a feature find their own answer.
      final asked = core.ask('stats');
      await Future<void>.delayed(Duration.zero);
      final q = (jsonDecode(bridge.sent.last) as Map)['v'] as Map;
      bridge.push({
        'event': {
          't': 'told',
          'topic': 'stats',
          'v': {'q': -1, 'cpu': 1},
        },
      });
      bridge.push({
        'event': {
          't': 'told',
          'topic': 'stats',
          'v': {'q': q['q'], 'cpu': 42},
        },
      });
      expect((await asked)['cpu'], 42);
    });
  });
}
