import 'package:flutter/services.dart' hide TextInput;
import 'package:flutter_test/flutter_test.dart';
import 'package:yfph/core/bluetooth_keyboard.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/pad/state.dart';
import 'package:yfph/core/phone_system.dart';
import 'package:yfph/phone/bluetooth/bluetooth_screen.dart';
import 'package:yfph/phone/keyboard/keyboard_screen.dart';
import 'package:yfph/ui/bluetooth.dart';

import '../support/pump.dart';
import '../support/shots.dart';

const _channel = MethodChannel('test/hid');
const _events = EventChannel('test/hid/events');

/// Android's side: what it was asked, and what it answers.
class _Android {
  _Android(this.t) {
    t.binding.defaultBinaryMessenger
      ..setMockMethodCallHandler(_channel, (call) async {
        calls.add(call);
        return switch (call.method) {
          'show' => answer,
          'hosts' => hosts,
          'connect' => true,
          _ => null,
        };
      })
      ..setMockStreamHandler(
        _events,
        MockStreamHandler.inline(
          onListen: (_, sink) {
            this.sink = sink;
          },
        ),
      );
    system.listen();
    addTearDown(keyboard.dispose);
  }

  final WidgetTester t;
  final calls = <MethodCall>[];
  String answer = 'on';
  List<Map<String, Object?>> hosts = [
    {'address': 'a', 'name': 'Living room TV', 'tv': true, 'on': true},
    {'address': 'b', 'name': 'Work laptop', 'tv': false, 'on': false},
  ];
  MockStreamHandlerEventSink? sink;
  late final system = PhoneSystem(events: _events);
  late final keyboard = BluetoothKeyboard(channel: _channel, system: system);

  List<(int, List<int>)> get reports => [
    for (final c in calls)
      if (c.method == 'sendReport')
        ((c.arguments as Map)['id'] as int, (c.arguments as Map)['data'] as Uint8List),
  ];
}

FakeCore _phone([DeviceKind kind = DeviceKind.android]) {
  final core = FakeCore(
    start: FakeCore.connected(meKind: kind),
    delay: Duration.zero,
  );
  addTearDown(core.dispose);
  return core;
}

void main() {
  test('the bytes of keys, moves and media', () {
    final a = BluetoothKeyboard.encodeTextReports('A');
    expect(a.unmappable, isEmpty);
    expect(a.reports.first, [0x02, 0, 0x04, 0, 0, 0, 0, 0]);
    expect(BluetoothKeyboard.encodeCombo(modifiers: 0x02, usage: 0x2B), [
      0x02, 0, 0x2B, 0, 0, 0, 0, 0, //
    ]);
    expect(BluetoothKeyboard.encodeMouseReport(dx: -5, dy: 3), [0, 0xFB, 0x03, 0]);
    expect(BluetoothKeyboard.encodeMediaReport(MediaKey.up), [0xE9, 0]);
    expect(BluetoothKeyboard.encodeTextReports('Café ☕').unmappable, containsAll(['é', '☕']));
  });

  test('a report holds everything that is pressed', () {
    final r = HidReports();
    // A drag keeps its button, and a long way goes in pieces.
    expect(r.of(const ButtonInput(MouseButton.left, down: true)).single.$2, [1, 0, 0, 0]);
    expect(r.of(const MoveInput(200, 0)).map((x) => x.$2), [
      [1, 127, 0, 0],
      [1, 73, 0, 0],
    ]);
    expect(r.of(const ButtonInput(MouseButton.left, down: false)).single.$2, [0, 0, 0, 0]);
    // Slow moves add up instead of getting lost.
    expect(r.of(const MoveInput(0.4, 0)), isEmpty);
    expect(r.of(const MoveInput(0.4, 0)), isEmpty);
    expect(r.of(const MoveInput(0.4, 0)).single.$2, [0, 1, 0, 0]);
    // Two keys at once.
    r.of(const KeyInput(0x1A, down: true));
    expect(r.of(const KeyInput(0x07, down: true)).single.$2, [0, 0, 0x1A, 0x07, 0, 0, 0, 0]);
    expect(r.of(const KeyInput(0x1A, down: false)).single.$2, [0, 0, 0x07, 0, 0, 0, 0, 0]);
    r.of(const KeyInput(0x07, down: false));
    expect(r.of(const ComboInput([0xE0, 0xE1, 0x1D])).map((x) => x.$2), [
      [3, 0, 0x1D, 0, 0, 0, 0, 0],
      [0, 0, 0, 0, 0, 0, 0, 0],
    ]);
    expect(r.of(const TextInput('a', back: 1)), hasLength(4));
  });

  test('the whole gamepad in nine bytes', () {
    expect(BluetoothKeyboard.encodePad(PadState.neutral), [0, 0, 0, 128, 127, 128, 127, 0, 0]);
    final pad = BluetoothKeyboard.encodePad(
      const PadState(
        buttons: PadButtons.a | PadButtons.y | PadButtons.dpadUp | PadButtons.dpadRight,
        lx: 32767,
        ly: 32767,
        rt: 255,
      ),
    );
    expect(pad, [0x11, 0, 2, 255, 0, 128, 127, 0, 255]);
  });

  testWidgets('switching it on shows the paired devices, and typing goes to the one in use', (
    t,
  ) async {
    final android = _Android(t);
    final over = [bluetoothProvider.overrideWith(() => BluetoothNotifier(android.keyboard))];
    await pumpScreen(t, const BluetoothScreen(), core: _phone(), overrides: over);
    expect(find.text('Living room TV'), findsNothing);
    await t.tap(find.text('Show up as “yfph keyboard”'));
    await t.pump();
    await t.pump();
    expect(find.text('In use'), findsOneWidget);
    expect(find.text('Open touchpad for Living room TV'), findsOneWidget);

    await t.tap(find.text('Work laptop'));
    await t.pump();
    expect(android.calls.last.method, 'connect');
    expect(android.calls.last.arguments, 'b');
    android.hosts = [
      {'address': 'b', 'name': 'Work laptop', 'tv': false, 'on': true},
    ];
    android.sink!.success({'k': 'hid', 'v': android.hosts});
    await t.pump(const Duration(seconds: 9));
    expect(find.text('Open touchpad for Work laptop'), findsOneWidget);

    android.keyboard.send(const KeyInput(0x04, down: true));
    await t.pump();
    expect(android.reports.last.$2, [0, 0, 4, 0, 0, 0, 0, 0]);

    await pumpScreen(t, const KeyboardScreen(), core: _phone(), overrides: over);
    await t.pump();
    expect(find.text('Typing on Work laptop'), findsOneWidget);
    android.keyboard.send(const TextInput('é'));
    await t.pump();
    expect(find.textContaining('Left out: é'), findsOneWidget);
  });

  testWidgets('says at once when it cannot work', (t) async {
    final android = _Android(t)..answer = 'off';
    final over = [bluetoothProvider.overrideWith(() => BluetoothNotifier(android.keyboard))];
    await pumpScreen(
      t,
      const BluetoothScreen(),
      core: _phone(),
      overrides: over,
      size: const Size(320, 900),
      text: 1.6,
    );
    await t.tap(find.text('Show up as “yfph keyboard”'));
    await t.pump();
    await t.pump();
    expect(find.text('Your phone’s maker turned this off'), findsOneWidget);
    expect(find.text('Show up as “yfph keyboard”'), findsNothing);
    expect(t.takeException(), isNull);

    await pumpScreen(t, const BluetoothScreen(), core: _phone(DeviceKind.ios), overrides: over);
    expect(find.textContaining('do not let apps act'), findsOneWidget);
  });

  testWidgets('picture', (t) async {
    final android = _Android(t);
    await android.keyboard.show();
    await shoot(
      t,
      'Bluetooth',
      const BluetoothScreen(),
      core: _phone(),
      size: const Size(390, 958),
      overrides: [bluetoothProvider.overrideWith(() => BluetoothNotifier(android.keyboard))],
    );
  });
}
