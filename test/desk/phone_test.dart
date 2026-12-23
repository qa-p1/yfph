import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/desk/phone/pc_phone_screen.dart';
import 'package:yfph/media/camera_view.dart';

import '../support/pump.dart';
import '../support/shots.dart';

FakeCore _core({bool on = true, DeviceKind kind = DeviceKind.android}) {
  final base = FakeCore.connected(meKind: DeviceKind.windows);
  final phone = base.devices.firstWhere((d) => d.kind.isPhone);
  final core = FakeCore(
    start: base.copyWith(
      devices: [phone.copyWith(id: 'pixel', kind: kind, link: LinkStatus.connected)],
      roles: {
        if (on) 'pixel': {RoleId.phoneScreen: const RoleStatus(run: RoleRun.on)},
      },
    ),
    delay: Duration.zero,
  );
  addTearDown(core.dispose);
  return core;
}

const _size = Size(1040, 820);

List<Tell> _told(FakeCore c, String topic) =>
    c.recordedCommands.whereType<Tell>().where((x) => x.topic == topic).toList();

void main() {
  testWidgets('clicking, dragging, the wheel and typing reach the phone', (t) async {
    final core = _core();
    await pumpScreen(t, const PcPhoneScreen(), core: core, size: _size);
    await t.pump();
    final box = t.getRect(find.byType(CameraView));
    final g = await t.startGesture(box.center);
    await g.moveTo(box.center + Offset(0, box.height / 4));
    await g.up();
    final touches = _told(core, 'phone.touch');
    expect(touches.first.to, 'pixel');
    expect(touches.first.v['do'], 'down');
    expect(touches.first.v['x'], closeTo(0.5, 0.01));
    expect(touches.last.v['do'], 'up');
    expect(touches.last.v['y'], closeTo(0.75, 0.01));

    await t.sendKeyEvent(LogicalKeyboardKey.keyH, character: 'h');
    await t.sendKeyEvent(LogicalKeyboardKey.enter);
    expect(_told(core, 'phone.text').single.v, {'text': 'h'});
    expect(_told(core, 'phone.key').single.v, {'key': 'enter'});

    core.recordedCommands.clear();
    final mouse = TestPointer(9, PointerDeviceKind.mouse)..hover(box.center);
    await t.sendEventToBinding(mouse.scroll(const Offset(0, 100)));
    await t.pump(const Duration(milliseconds: 200));
    final wheel = _told(core, 'phone.touch').map((x) => x.v['do']);
    expect(wheel, ['down', 'move', 'up']);

    await t.tap(find.bySemanticsLabel('Home'));
    expect(_told(core, 'phone.key').last.v, {'key': 'home'});
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('a notification is answered and removed, a call is taken', (t) async {
    final core = _core();
    await pumpScreen(t, const PcPhoneScreen(), core: core, size: _size);
    await t.pump();
    await t.pump();
    expect(find.text('3 new'), findsOneWidget);
    expect(find.text('Dad is calling'), findsOneWidget);
    await t.tap(find.text('Answer'));
    await t.pump();
    expect(_told(core, 'note.call').single.v['do'], 'answer');

    await t.showKeyboard(find.byType(TextField));
    await t.enterText(find.byType(TextField), 'Yes! Usual place.');
    await t.testTextInput.receiveAction(TextInputAction.send);
    await t.pump();
    await t.pump();
    expect(_told(core, 'note.reply').single.v, containsPair('text', 'Yes! Usual place.'));
    expect(find.text('Yes! Usual place.'), findsOneWidget);

    await t.tap(find.bySemanticsLabel('Remove Parcel'));
    await t.pump();
    expect(_told(core, 'note.dismiss').single.v['key'], 'parcel');
    expect(find.text('2 new'), findsOneWidget);
    core.say('note.gone', {'key': 'dad'}, 'pixel');
    await t.pump();
    await t.pump();
    expect(find.text('Dad is calling'), findsNothing);
    await t.pumpWidget(const SizedBox());
    expect(_told(core, 'phone.notes').last.v, {'on': false});
  });

  testWidgets('what is not allowed yet is said, with the way to it', (t) async {
    final core = _core();
    core.answers['phone.look'] = (_) => const {'touch': false, 'notes': false};
    await pumpScreen(t, const PcPhoneScreen(), core: core, size: _size);
    await t.pump();
    await t.pump();
    expect(find.text('You only see it so far.'), findsOneWidget);
    await t.tap(find.text('Open that page on the phone').first);
    await t.pump();
    expect(_told(core, 'phone.settings').single.v['page'], 'touch');
    await t.pumpWidget(const SizedBox());

    final iphone = _core(on: false, kind: DeviceKind.ios);
    await pumpScreen(t, const PcPhoneScreen(), core: iphone, size: _size);
    expect(find.text('This needs an Android phone'), findsOneWidget);
    await t.tap(find.text('Ring it'));
    await t.pump();
    expect(iphone.recordedCommands.whereType<RingDevice>().single.id, 'pixel');
  });

  testWidgets('starting, a screenshot and a film', (t) async {
    final core = _core(on: false);
    await pumpScreen(t, const PcPhoneScreen(), core: core, size: const Size(420, 1800), text: 1.6);
    await t.pump();
    expect(t.takeException(), isNull);
    await t.tap(find.text('Show the screen'));
    await t.pump();
    await t.pump();
    expect(core.recordedCommands.whereType<StartRole>().single.role, RoleId.phoneScreen);
    await t.tap(find.text('Screenshot'));
    await t.pump();
    await t.pump();
    expect(find.text('Saved as Phone.png in your pictures'), findsOneWidget);
    await t.tap(find.text('Record'));
    await t.pump();
    await t.pump();
    expect(find.text('Stop recording'), findsOneWidget);
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('picture', (t) async {
    await shoot(t, 'PCPhone', const PcPhoneScreen(), core: _core(), size: _size);
    await t.pumpWidget(const SizedBox());
  });
}
