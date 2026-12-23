import 'package:flutter_test/flutter_test.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/desk/tray/tray_menu.dart';

void main() {
  test('the menu says what is live and switches it', () {
    final s = FakeCore.connected(meKind: DeviceKind.windows);
    const mic = RoleStatus(run: RoleRun.on, settings: {'muted': true});
    final live = s.copyWith(
      roles: {
        'phone-main': {RoleId.mic: mic},
      },
      runningPreset: s.presets.first.id,
    );
    final menu = trayMenu(live);
    expect(menu.first.label, 'In use: Mic');
    TrayLine line(String label) => menu.firstWhere((l) => l.label == label);
    expect(line('Mic').on, isTrue);
    expect((line('Mic').act! as TrayRun).command, const StopRole('phone-main', RoleId.mic));
    expect(line('Mute the mic').on, isTrue);
    expect(line('Webcam').on, isFalse);
    expect((line('Webcam').act! as TrayRun).command, isA<StartRole>());
    expect((line('Presets').more.first.act! as TrayRun).command, isA<StopPreset>());
    expect((line('Presets').more[1].act! as TrayRun).command, isA<StartPreset>());
    expect(line('Stop all').act, isA<TrayRun>());
    expect(menu.last.act, isA<TrayQuit>());
  });

  test('without a phone its switches do nothing, and the menu stays the same', () {
    final s = FakeCore.connected(meKind: DeviceKind.linux)
        .copyWith(devices: const [], roles: const {});
    final menu = trayMenu(s);
    expect(menu.first.label, 'Nothing is in use');
    expect(menu.firstWhere((l) => l.label == 'Webcam').act, isNull);
    expect(menu.any((l) => l.label == 'Stop all'), isFalse);
    expect(menu.map((l) => l.sign), trayMenu(s).map((l) => l.sign));
  });
}
