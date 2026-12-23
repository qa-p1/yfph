import 'package:yfph/core/commands.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/ui/roles.dart';

/// What a line of the tray menu does.
sealed class TrayDo {
  const TrayDo();
}

class TrayRun extends TrayDo {
  const TrayRun(this.command);
  final Command command;
}

class TrayOpen extends TrayDo {
  const TrayOpen();
}

class TrayQuit extends TrayDo {
  const TrayQuit();
}

/// A line of the tray menu. Without [act] it only says something.
class TrayLine {
  const TrayLine(this.label, {this.act, this.on, this.more = const []});
  const TrayLine.space() : label = '', act = null, on = null, more = const [];

  final String label;
  final TrayDo? act;

  /// Shows a tick when it is there and true.
  final bool? on;
  final List<TrayLine> more;

  /// To see whether the menu has to be made again.
  String get sign => '$label|$on|${act.runtimeType}|${more.map((m) => m.sign).join(',')}';
}

/// The phone that a switch in the tray is about: the one that does it now, or the one in use.
Device? trayPhone(CoreState s, RoleId role) {
  final there = s.devices.where((d) => d.kind.isPhone && d.link == LinkStatus.connected).toList();
  return there.where((d) => isLive(s.roles[d.id]?[role])).firstOrNull ??
      there.where((d) => d.active).firstOrNull ??
      there.firstOrNull;
}

/// What the switch "Webcam" is about: the desk and an avatar are webcams too.
RoleId webcamRole(CoreState s) =>
    s.roles.keys.map((id) => s.webcam(id)?.$1).nonNulls.firstOrNull ?? RoleId.camera;

bool isLive(RoleStatus? r) => r?.run == RoleRun.on || r?.run == RoleRun.starting;

/// The menu of the tray for this moment.
List<TrayLine> trayMenu(CoreState s) {
  final live = {
    for (final roles in s.roles.values)
      for (final r in roles.entries)
        if (isLive(r.value)) r.key,
  };
  TrayLine job(RoleId role, String label) {
    final phone = trayPhone(s, role);
    if (phone == null) return TrayLine(label);
    final on = isLive(s.roles[phone.id]?[role]);
    return TrayLine(
      label,
      on: on,
      act: TrayRun(on ? StopRole(phone.id, role) : StartRole(phone.id, role)),
    );
  }

  final mic = trayPhone(s, RoleId.mic);
  final micRole = mic == null ? null : s.roles[mic.id]?[RoleId.mic];
  final muted = micRole?.settings['muted'] == true;
  return [
    TrayLine(
      live.isEmpty
          ? 'Nothing is in use'
          : 'In use: ${[for (final r in live) roleMetas[r]?.title ?? r.wire].join(', ')}',
    ),
    const TrayLine.space(),
    job(RoleId.mic, 'Mic'),
    if (mic != null && isLive(micRole))
      TrayLine(
        'Mute the mic',
        on: muted,
        act: TrayRun(ChangeRole(mic.id, RoleId.mic, {'muted': !muted})),
      ),
    job(webcamRole(s), 'Webcam'),
    if (s.presets.isNotEmpty)
      TrayLine(
        'Presets',
        more: [
          for (final p in s.presets)
            TrayLine(
              p.name,
              on: s.runningPreset == p.id,
              act: TrayRun(s.runningPreset == p.id ? const StopPreset() : StartPreset(p.id)),
            ),
        ],
      ),
    if (live.isNotEmpty) const TrayLine('Stop all', act: TrayRun(StopAll())),
    const TrayLine.space(),
    const TrayLine('Open yfph', act: TrayOpen()),
    const TrayLine('Quit', act: TrayQuit()),
  ];
}
