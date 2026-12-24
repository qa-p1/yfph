import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/phone_system.dart';
import 'package:yfph/media/phone_edge.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  final messenger = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
  late List<MethodCall> calls;
  late FakeCore core;
  late PhoneEdge edge;
  var now = DateTime(2026);

  setUp(() {
    calls = [];
    messenger.setMockMethodCallHandler(const MethodChannel('yfph/phone'), (c) async {
      calls.add(c);
      return c.method == 'access' ? {'touch': true} : true;
    });
    core = FakeCore(
      start: FakeCore.connected(meKind: DeviceKind.android),
      delay: Duration.zero,
    );
    edge = PhoneEdge(
      core,
      PhoneSystem.instance,
      size: () => const Size(400, 800),
      clock: () => now,
    );
  });

  tearDown(() {
    edge.dispose();
    messenger.setMockMethodCallHandler(const MethodChannel('yfph/phone'), null);
    return core.dispose();
  });

  Future<void> tell(String topic, Map<String, Object?> v, [String from = 'pc-desk']) async {
    core.emitEvent(ToldEvent(from: from, topic: topic, v: v));
    await Future<void>.delayed(Duration.zero);
  }

  List<Map<Object?, Object?>> of(String method) => [
    for (final c in calls)
      if (c.method == method && c.arguments is Map) c.arguments as Map<Object?, Object?>,
  ];

  test('nothing is touched before the pointer came, or for somebody else', () async {
    await tell('edge.do', {'b': 'left', 'd': true});
    await tell('edge.enter', {'side': 'left', 'at': 0.5});
    await tell('edge.do', {'b': 'left', 'd': true}, 'pc-mac');
    expect(of('touch'), isEmpty);
    expect(of('pointer').single, {'x': 0.02, 'y': 0.5, 'on': true});
    final can = core.recordedCommands.whereType<Tell>().last;
    expect((can.topic, can.to, can.v['can']), ('edge.can', 'pc-desk', true));
  });

  test('it moves, drags, types and lets go when the computer leaves', () async {
    await tell('edge.enter', {'side': 'left', 'at': 0.5});
    await tell('edge.do', {
      'm': [192, 80],
    });
    expect(of('pointer').last, {'x': 0.5, 'y': 0.6, 'on': true});
    await tell('edge.do', {'b': 'left', 'd': true});
    await tell('edge.do', {
      'm': [40, 0],
    });
    expect([for (final t in of('touch')) t['do']], ['down', 'move']);
    await tell('edge.do', {'k': 4, 'd': true, 't': 'ä'});
    await tell('edge.do', {'k': 0x2A, 'd': true});
    await tell('edge.do', {'k': 224, 'd': true});
    await tell('edge.do', {'k': 0x19, 'd': true, 't': 'v'});
    expect(
      [
        for (final c in calls)
          if (c.method == 'text' || c.method == 'key') c.arguments,
      ],
      ['ä', 'delete', 'paste'],
    );
    await tell('edge.leave', const {});
    expect(of('touch').last['do'], 'up');
    expect(of('pointer').last, {'on': false});
  });

  test('a push past the side goes back, but not a short one', () async {
    await tell('edge.enter', {'side': 'left', 'at': 0.25});
    int outs() =>
        core.recordedCommands.whereType<Tell>().where((c) => c.topic == 'edge.out').length;
    for (var i = 0; i < 10; i++) {
      now = now.add(const Duration(milliseconds: 15));
      await tell('edge.do', {
        'm': [-20, 0],
      });
    }
    expect(outs(), 0);
    for (var i = 0; i < 10; i++) {
      now = now.add(const Duration(milliseconds: 15));
      await tell('edge.do', {
        'm': [-20, 0],
      });
    }
    expect(outs(), 1);
  });
}
