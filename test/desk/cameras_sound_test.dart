import 'dart:convert';
import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/desk/cameras/pc_cameras_screen.dart';
import 'package:yfph/core/voices.dart';
import 'package:yfph/desk/sound/fader.dart';
import 'package:yfph/desk/sound/pc_sound_screen.dart';
import 'package:yfph/ui/camera_parts.dart';
import 'package:yfph/ui/sample_picture.dart';

import '../support/pump.dart';
import '../support/shots.dart';

/// A desk with these roles on the phones.
FakeCore _core(Map<String, Map<RoleId, Map<String, Object?>>> roles) => FakeCore(
  start: FakeCore.connected(meKind: DeviceKind.windows).copyWith(
    roles: {
      for (final e in roles.entries)
        e.key: {
          for (final r in e.value.entries) r.key: RoleStatus(run: RoleRun.on, settings: r.value),
        },
    },
  ),
  delay: Duration.zero,
);

Iterable<Tell> _told(FakeCore c, String topic) =>
    c.recordedCommands.whereType<Tell>().where((t) => t.topic == topic);

final List<Voice> _voices = [
  for (final v in jsonDecode(File('assets/voices.json').readAsStringSync()) as List)
    (v as Map).cast<String, Object?>(),
];

const _desk = Size(1040, 900);

void main() {
  testWidgets('cameras: start one, cut, change its look', (t) async {
    final core = _core({});
    await pumpScreen(t, const PcCamerasScreen(), core: core, size: _desk);
    await t.pump();
    expect(find.text('No camera is on'), findsOneWidget);
    // Nothing is claimed about a camera that is off.
    expect(find.text('Zoom'), findsNothing);
    await t.tap(find.text('Start the camera'));
    await t.pump();
    await t.pump();
    expect(core.now.roles['phone-main']![RoleId.camera]!.run, RoleRun.on);
    expect(find.byType(SamplePicture), findsWidgets);
    await t.tap(find.text('Old phone'));
    await t.pump();
    await t.pump();
    expect(_told(core, 'director').last.v['active'], 'phone-old');
    await t.tap(find.text('Blur').first);
    await t.pump();
    final change = core.recordedCommands.whereType<ChangeRole>().last;
    expect((change.phoneId, change.settings['background']), ('phone-old', 'blur'));
    await t.ensureVisible(find.text('Picture in picture'));
    await t.tap(find.text('Picture in picture'));
    await t.pump();
    expect((_told(core, 'director').last.v['pip']! as Map)['source'], 'phone-main');
    expect(find.byType(CornerPicture), findsOneWidget);
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('cameras: words for the teleprompter go to the phone', (t) async {
    final core = _core({
      'phone-main': {RoleId.camera: const {}},
    });
    await pumpScreen(t, const PcCamerasScreen(), core: core, size: _desk);
    await t.pump();
    await t.ensureVisible(find.text('Teleprompter'));
    await t.tap(find.text('Teleprompter'));
    await t.pump();
    await t.pump();
    expect(_told(core, 'page.open').single.v['page'], 'prompter');
    await t.ensureVisible(find.text('Start or pause'));
    await t.tap(find.text('Start or pause'));
    expect(_told(core, 'prompter').last.v['do'], 'toggle');
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('cameras: a phone that waits for its button can be pressed from here', (t) async {
    final core = _core({});
    core.answers['shoot'] = (_) => const {
      'phones': [
        {'id': 'phone-old', 'name': 'Old phone'},
      ],
    };
    await pumpScreen(t, const PcCamerasScreen(), core: core, size: _desk);
    await t.pump();
    await t.ensureVisible(find.text('Take a photo'));
    await t.tap(find.text('Take a photo'));
    await t.pump();
    expect(_told(core, 'shoot.now').single.v['phone'], 'phone-old');
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('sound: faders move with the mouse and the keys', (t) async {
    final core = _core({
      'phone-main': {
        RoleId.mic: const {'level': .78},
      },
    });
    await pumpScreen(t, const PcSoundScreen(), core: core, size: _desk);
    await t.pump();
    final discord = find.ancestor(of: find.text('Discord'), matching: find.byType(Fader));
    expect(find.descendant(of: discord, matching: find.text('55%')), findsOneWidget);
    await t.tapAt(t.getCenter(discord) - const Offset(0, 80));
    await t.pump();
    final v = _told(core, 'mixer.app').last.v;
    expect(v['id'], 'discord');
    expect(v['volume'], greaterThan(.7));
    await t.sendKeyEvent(LogicalKeyboardKey.tab);
    await t.pump();
    final mic = find.ancestor(of: find.text('78%'), matching: find.byType(Fader));
    await t.tapAt(t.getCenter(mic));
    await t.pump();
    expect(core.recordedCommands.whereType<ChangeRole>().last.settings.keys, ['level']);
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('sound: voices and clips do what they say', (t) async {
    final core = _core({
      'phone-main': {RoleId.mic: const {}},
    });
    await pumpScreen(
      t,
      const PcSoundScreen(),
      core: core,
      size: _desk,
      overrides: [voicesProvider.overrideWith((ref) => _voices)],
    );
    await t.pump();
    await t.ensureVisible(find.text('Deep'));
    await t.tap(find.text('Deep'));
    await t.pump();
    final voice = core.recordedCommands.whereType<ChangeRole>().last.settings['voice_fx']! as Map;
    expect(voice['name'], 'Deep');
    expect(voice['pitch'], lessThan(0));
    await t.ensureVisible(find.text('Applause'));
    await t.tap(find.text('Applause'));
    await t.pump();
    expect(_told(core, 'sounds.tap').single.v['id'], isNotEmpty);
    await t.ensureVisible(find.textContaining('Send PC sound to My phone'));
    await t.tap(find.textContaining('Send PC sound to My phone'));
    await t.pump();
    final start = core.recordedCommands.whereType<StartRole>().last;
    expect((start.phoneId, start.role), ('phone-main', RoleId.pcSound));
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('both look like their pictures and fit a small window', (t) async {
    FakeCore full() => _core({
      'phone-main': {
        RoleId.camera: const {'follow': true, 'zoom': 2.2, 'brightness': .08, 'warmth': -.08},
        RoleId.mic: const {'level': .78, 'clip_call': .48},
      },
      'phone-old': {RoleId.camera: const {}},
    });
    for (final (name, page) in const [
      ('PCCameras', PcCamerasScreen()),
      ('PCSound', PcSoundScreen()),
    ]) {
      await shoot(
        t,
        name,
        page,
        core: full(),
        size: _desk,
        overrides: [voicesProvider.overrideWith((ref) => _voices)],
      );
      await t.pumpWidget(const SizedBox());
      await pumpScreen(t, page, core: full(), size: const Size(420, 800), text: 1.6);
      await t.pump();
      expect(t.takeException(), isNull, reason: name);
      await t.pumpWidget(const SizedBox());
    }
  });
}
