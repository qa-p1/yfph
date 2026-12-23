import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/ui/roles.dart';

const _res = {720: '720p', 1080: '1080p', 2160: '4K'};

/// What a preset can set for a role: key, name, and its choices.
const presetChoices = <RoleId, List<(String, String, Map<Object, String>)>>{
  RoleId.camera: [
    ('lens', 'Camera', {'front': 'Front', 'back': 'Back'}),
    ('res', 'Picture', _res),
    ('fps', 'Frames', {30: '30 a second', 60: '60 a second'}),
    ('background', 'Behind you', {'none': 'My room', 'blur': 'Blurred'}),
  ],
  RoleId.mic: [
    ('muted', 'Starts', {false: 'Live', true: 'Muted'}),
    ('denoise', 'Noise', {true: 'Removed', false: 'Left in'}),
    ('steady', 'Loudness', {true: 'Steady', false: 'As it is'}),
  ],
  RoleId.pcSound: [
    ('mute_pc', 'Speakers of the PC', {true: 'Off', false: 'On'}),
  ],
  RoleId.watch: [
    ('mode', 'Watch', {'pet': 'A pet', 'baby': 'A baby', 'home': 'The home'}),
    ('lullaby', 'Lullaby', {'': 'None', 'box': 'Music box', 'rain': 'Rain', 'heart': 'Heartbeat'}),
  ],
};

/// `Back camera, blurred room`, or what the role is when nothing is set.
String presetDetail(PresetRole r, Deck deck) {
  final s = r.settings;
  final parts = switch (r.role) {
    RoleId.camera => [
      if (s['lens'] != null) s['lens'] == 'back' ? 'back camera' : 'front camera',
      if (_res[s.num0('res').toInt()] case final t?) s.num0('fps') == 60 ? '$t at 60' : t,
      if (s['background'] == 'blur') 'blurred room',
    ],
    RoleId.mic => [
      if (s['voice'] case {'id': final Object id, 'name': final Object name} when id != 'me')
        '$name voice',
      if (s.yes('denoise')) 'noise removed',
      if (s.yes('muted')) 'starts muted',
    ],
    RoleId.deck => [
      if (deck.pages.where((p) => p.id == s['page']).firstOrNull case final p?) '${p.name} page',
    ],
    RoleId.pcSound => [if (s.yes('mute_pc')) 'the PC is silent'],
    RoleId.watch => [
      if (s['mode'] case final String m) 'watch a $m',
      if (s.str('lullaby').isNotEmpty) 'lullaby',
    ],
    _ => const <String>[],
  };
  if (parts.isEmpty) return roleMetas[r.role]?.homeSubtitle ?? '';
  final t = parts.join(', ');
  return t[0].toUpperCase() + t.substring(1);
}

/// The page to be on while a preset runs. Null when it has none to look at.
String? presetPage(Preset p) {
  final all = {for (final r in p.roles) r.role};
  const hands = [
    RoleId.gamepad,
    RoleId.slides,
    RoleId.scan,
    RoleId.draw,
    RoleId.touchpad,
    RoleId.keyboard,
    RoleId.deck,
    RoleId.watch,
    RoleId.pads,
    RoleId.screen,
    RoleId.wall,
  ];
  for (final r in hands) {
    if (all.contains(r)) return roleMetas[r]?.route;
  }
  if (all.contains(RoleId.mic)) return '/meeting';
  return roleMetas[p.roles.firstOrNull?.role]?.route;
}
