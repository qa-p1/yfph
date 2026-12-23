import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:path_provider/path_provider.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/lullaby.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/phone_system.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/media/phone_media.dart';
import 'package:yfph/phone/camera/camera_look_screen.dart';
import 'package:yfph/phone/camera/camera_picture.dart';
import 'package:yfph/phone/watch/area_draw.dart';
import 'package:yfph/phone/watch/clips.dart';
import 'package:yfph/ui/dim.dart';
import 'package:yfph/ui/parts.dart';
import 'package:yfph/ui/sample_dog.dart';
import 'package:yfph/ui/screen_parts.dart';

/// Keeps an eye on a pet, a baby or the home (`Watch.png`, always dark). A phone either watches
/// itself, or shows what another phone sees.
class WatchScreen extends ConsumerStatefulWidget {
  const WatchScreen({super.key});

  @override
  ConsumerState<WatchScreen> createState() => _WatchScreenState();
}

class _WatchScreenState extends ConsumerState<WatchScreen> {
  late final CoreApi _core = ref.read(coreProvider);

  /// The other phone that is shown, when there are several.
  String? _chosen;
  bool _drawing = false;
  bool _talking = false;
  bool _asked = false;
  Timer? _clock;

  /// The shape of what the other phone sends. Made-up devices have the shape of the drawing.
  Size _seen = const Size(400, 600);

  @override
  void initState() {
    super.initState();
    _clock = Timer.periodic(const Duration(seconds: 20), (_) => setState(() {}));
  }

  @override
  void dispose() {
    _clock?.cancel();
    if (_talking) unawaited(PhoneSystem.instance.call<bool>('voice.done'));
    super.dispose();
  }

  void _set(String? other, Map<String, Object?> patch) {
    if (other == null) return ref.setRole(RoleId.watch, patch);
    final topic = ref.read(topicProvider('watch').notifier);
    final now = ref.read(topicProvider('watch')) ?? const {};
    topic.show({
      'cams': [
        for (final c in now.maps('cams'))
          if (c.str('id') == other)
            {
              ...c,
              'set': {...?(c['set'] as Map<Object?, Object?>?)?.cast<String, Object?>(), ...patch},
            }
          else
            c,
      ],
    });
    unawaited(tryIt(context, () => _core.ask('watch.set', {'phone': other, 'patch': patch})));
  }

  Future<File> _voice() async => File('${(await getTemporaryDirectory()).path}/yfph_say.m4a');

  Future<void> _talk() async {
    if (_talking) return;
    setState(() => _talking = true);
    final f = await _voice();
    final ok = await PhoneSystem.instance.call<bool>('voice.record', f.path);
    if (ok != true && mounted) {
      setState(() => _talking = false);
      say(context, 'Allow the microphone for yfph in the settings of your phone.');
    }
  }

  Future<void> _talked(String to) async {
    if (!_talking) return;
    setState(() => _talking = false);
    if (await PhoneSystem.instance.call<bool>('voice.done') != true) {
      if (mounted) say(context, 'Hold the button while you speak.');
      return;
    }
    if (!mounted) return;
    await tryIt(context, () async {
      final file = await sendFile(_core, await (await _voice()).readAsBytes());
      await _core.ask('watch.say', {'phone': to, 'file': file});
    });
  }

  void _lullaby(String? other, Map<String, Object?> s) => unawaited(
    showYfSheet<void>(
      context,
      builder: (context) {
        var now = Lullaby.of(s['lullaby']);
        var end = s['lullaby_end'] != false;
        return StatefulBuilder(
          builder: (context, set) => Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            spacing: YfSpace.l,
            children: [
              Text('Lullaby', style: YfType.heading.copyWith(color: context.yf.ink)),
              YfChips<Lullaby?>(
                choices: [
                  const YfChoice(null, 'Off'),
                  for (final l in Lullaby.values) YfChoice(l, l.label),
                ],
                value: now,
                onChanged: (l) {
                  set(() => now = l);
                  _set(other, {'lullaby': l?.name});
                },
              ),
              YfSwitchRow(
                icon: Ph.timer,
                title: 'Stop after half an hour',
                value: end,
                onChanged: (v) {
                  set(() => end = v);
                  _set(other, {'lullaby_end': v});
                },
              ),
            ],
          ),
        );
      },
    ),
  );

  Future<void> _listen(String room, bool on) async {
    if (!on) return ref.stopRole(RoleId.pcSound);
    if (ref.read(coreProvider).now.roles[_core.now.me.id]?[RoleId.pcSound]?.run == RoleRun.on) {
      ref.stopRole(RoleId.pcSound);
      await Future<void>.delayed(const Duration(milliseconds: 300));
      if (!mounted) return;
    }
    await ref.startRole(context, RoleId.pcSound, {'source': room});
  }

  @override
  Widget build(BuildContext context) => Theme(
    data: yfTheme(YfBrand.yfph.dark),
    child: Builder(builder: _page),
  );

  Widget _page(BuildContext context) {
    final p = context.yf;
    final pc = ref.watch(reachableProvider);
    final v = ref.watch(topicProvider('watch')) ?? const <String, Object?>{};
    final me = ref.live.me.id;
    final mine = ref.myRole(RoleId.watch);
    final watching = const {RoleRun.on, RoleRun.starting, RoleRun.paused}.contains(mine.run);
    final cams = v.maps('cams');
    final others = [
      for (final c in cams)
        if (c.str('id') != me) c,
    ];
    final other = watching
        ? null
        : others.where((c) => c.str('id') == _chosen).firstOrNull ?? others.firstOrNull;
    final to = other?.str('id');
    if (to != null && !_asked) {
      _asked = true;
      unawaited(PhoneSystem.instance.call<bool>('nudge.ask'));
    }
    final shown = other ?? cams.where((c) => c.str('id') == me).firstOrNull ?? const {};
    final s = other == null
        ? ref.roleSettings(RoleId.watch)
        : (other['set'] as Map<Object?, Object?>? ?? const {}).cast<String, Object?>();
    final mode = s.str('mode').isEmpty ? 'pet' : s.str('mode');
    final live = watching || other != null;
    final area = [
      for (final n in s['area'] as List<Object?>? ?? const <Object?>[])
        if (n is num) n.toDouble(),
    ];
    final now = DateTime.now();
    String two(int n) => '$n'.padLeft(2, '0');
    final name = other?.str('name') ?? ref.live.me.name;
    final heard = ref.myRole(RoleId.pcSound);
    final listening = heard.run == RoleRun.on && heard.settings['source'] == to && to != null;
    final fake = ref.watch(coreProvider) is FakeCore;
    final sender = ref.watch(phoneMediaProvider)?.watch.camera;

    final picture = other != null
        ? LookPicture(
            key: ValueKey(to),
            id: 'watch:$to',
            sample: const SampleDog(),
            onSize: (s) => setState(() => _seen = s),
          )
        : fake
        ? const SampleDog()
        : CameraPicture(
            front: false,
            of: sender,
            off: Center(child: Icon(Ph.securityCamera, size: 44, color: p.inkFaint)),
          );
    final upright = MediaQuery.orientationOf(context) == Orientation.portrait;
    final own = sender?.size ?? const Size(400, 600);
    final size = other != null || fake
        ? _seen
        : upright == own.height > own.width
        ? own
        : own.flipped;

    final clips = v.maps('clips');
    final fresh = [
      for (final c in clips)
        if (now.millisecondsSinceEpoch - c.num0('at') < 18 * 3600 * 1000) c,
    ];
    final few = (fresh.isEmpty ? clips : fresh).take(4).toList();

    YfSwitchRow alert(IconData icon, String title, String key, [String? detail]) => YfSwitchRow(
      icon: icon,
      title: title,
      detail: detail,
      value: s[key] != false,
      onChanged: (on) => _set(to, {key: on}),
    );

    final buttons = <Widget>[
      GestureDetector(
        onTapDown: to == null ? null : (_) => unawaited(_talk()),
        onTapUp: to == null ? null : (_) => unawaited(_talked(to)),
        onTapCancel: to == null ? null : () => unawaited(_talked(to)),
        child: _RoundButton(
          icon: Ph.microphone,
          label: _talking ? 'Speak' : 'Talk',
          on: _talking,
          onTap: to == null
              ? () => say(context, 'Open Watch on another phone to talk to this room.')
              : null,
        ),
      ),
      _RoundButton(
        icon: Ph.musicNotes,
        label: 'Lullaby',
        on: Lullaby.of(s['lullaby']) != null,
        onTap: live ? () => _lullaby(to, s) : null,
      ),
      _RoundButton(
        icon: Ph.lightbulb,
        label: 'Light',
        on: s['light'] == true,
        onTap: live ? () => _set(to, {'light': s['light'] != true}) : null,
      ),
    ];

    final page = YfPage(
      title: 'Watch',
      actions: [if (live) const YfLive('Watching')],
      bottom: other != null
          ? null
          : YfPrimaryButton(
              icon: watching ? Ph.stop : Ph.securityCamera,
              label: watching ? 'Stop watching' : 'Watch with this phone',
              busy: mine.run == RoleRun.starting,
              onTap: watching
                  ? () => ref.stopRole(RoleId.watch)
                  : pc == null
                  ? null
                  : () => unawaited(ref.startRole(context, RoleId.watch)),
            ),
      children: [
        if (mine.run == RoleRun.failed && mine.problem != null)
          FailureCard(failure: mine.problem!)
        else if (pc == null)
          Text(
            'Watch needs your computer: it looks, listens and keeps the films. It is not connected.',
            style: YfType.body.copyWith(color: p.warn),
          ),
        if (others.length > 1 && !watching)
          YfChips(
            choices: [for (final c in others) YfChoice(c.str('id'), c.str('name'))],
            value: to,
            onChanged: (id) => setState(() => _chosen = id),
          ),
        ClipRRect(
          borderRadius: BorderRadius.circular(YfRadii.picture),
          child: SizedBox(
            height: clampDouble(MediaQuery.sizeOf(context).height * .34, 200, 460),
            child: Stack(
              fit: StackFit.expand,
              children: [
                ColoredBox(color: p.surface, child: picture),
                if (live)
                  AreaDraw(
                    area: area,
                    picture: size,
                    drawing: _drawing,
                    onDrawn: (a) {
                      setState(() => _drawing = false);
                      _set(to, {'area': a});
                    },
                  ),
                Positioned(
                  left: 12,
                  top: 12,
                  right: 12,
                  child: Wrap(
                    spacing: 6,
                    runSpacing: 6,
                    children: [
                      if (live)
                        YfPill('$name, ${two(now.hour)}:${two(now.minute)}', onPicture: true),
                      if (shown['night'] == true)
                        const YfPill('Night view', icon: Ph.moon, onPicture: true),
                      if (shown['lost'] == true)
                        const YfPill('No picture right now', icon: Ph.warning, onPicture: true),
                    ],
                  ),
                ),
                if (live)
                  Positioned(
                    right: 12,
                    bottom: 12,
                    child: Row(
                      spacing: YfSpace.s,
                      children: [
                        if (_drawing && area.isNotEmpty)
                          PictureButton(
                            icon: Ph.trash,
                            label: 'Watch the whole picture',
                            onTap: () {
                              setState(() => _drawing = false);
                              _set(to, {'area': <double>[]});
                            },
                          ),
                        PictureButton(
                          icon: _drawing ? Ph.x : Ph.scribbleLoop,
                          label: _drawing ? 'Stop drawing' : 'Draw the area',
                          on: _drawing,
                          onTap: () => setState(() => _drawing = !_drawing),
                        ),
                      ],
                    ),
                  ),
              ],
            ),
          ),
        ),
        if (_drawing)
          Text(
            'Draw a line around what matters. Movement outside of it is ignored.',
            style: YfType.body.copyWith(color: p.inkSoft),
          ),
        YfChips(
          choices: const [
            YfChoice('pet', 'Pet', icon: Ph.pawPrint),
            YfChoice('baby', 'Baby', icon: Ph.baby),
            YfChoice('home', 'Home', icon: Ph.house),
          ],
          value: mode,
          onChanged: (m) => _set(to, {'mode': m}),
        ),
        LayoutBuilder(
          builder: (context, box) => box.maxWidth / MediaQuery.textScalerOf(context).scale(1) < 280
              ? Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  spacing: YfSpace.s,
                  children: buttons,
                )
              : Row(
                  spacing: YfSpace.cards,
                  children: [for (final b in buttons) Expanded(child: b)],
                ),
        ),
        if (to != null)
          YfCard.rows([
            YfSwitchRow(
              icon: Ph.ear,
              title: 'Listen',
              detail: 'Hear the room, also while the screen is off',
              value: listening,
              onChanged: (on) => unawaited(_listen(to, on)),
            ),
          ]),
        const YfSection('Alert me about'),
        YfCard.rows([
          alert(
            Ph.personSimpleWalk,
            'Movement',
            'alert_movement',
            area.isEmpty ? 'Anywhere in the picture' : 'Only inside the area you draw',
          ),
          alert(Ph.speakerHigh, switch (mode) {
            'baby' => 'Crying',
            'home' => 'Breaking glass and alarms',
            _ => 'Crying or barking',
          }, 'alert_sound'),
          alert(Ph.batteryLow, 'Phone battery low', 'alert_battery'),
        ]),
        if (watching)
          Text(
            defaultTargetPlatform == TargetPlatform.iOS
                ? 'Leave yfph open on this iPhone and plug it in. The screen goes dark by itself.'
                : 'Plug this phone in. The screen goes dark by itself.',
            style: YfType.small.copyWith(color: p.inkSoft),
          ),
        YfSection(
          fresh.isEmpty && clips.isNotEmpty ? 'Earlier' : 'Last night',
          note: 'Saved on ${ref.pcName}',
        ),
        if (few.isEmpty)
          Text(
            'What happens is filmed, from 5 seconds before until 10 seconds after.',
            style: YfType.body.copyWith(color: p.inkSoft),
          )
        else
          YfCard.rows([for (final c in few) ClipRow(key: ValueKey(c['id']), clip: c)]),
        if (clips.length > few.length)
          YfQuietButton(
            label: 'All ${clips.length} films',
            onPage: true,
            onTap: () => unawaited(showClips(context)),
          ),
      ],
    );
    return DimWhenIdle(on: watching, say: 'This phone is watching.', child: page);
  }
}

class _RoundButton extends StatelessWidget {
  const _RoundButton({required this.icon, required this.label, this.on = false, this.onTap});

  final IconData icon;
  final String label;
  final bool on;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return Semantics(
      button: true,
      toggled: on,
      label: label,
      excludeSemantics: true,
      child: Material(
        color: on ? p.accent : p.raised,
        borderRadius: BorderRadius.circular(YfRadii.quiet),
        child: InkWell(
          borderRadius: BorderRadius.circular(YfRadii.quiet),
          onTap: onTap,
          child: ConstrainedBox(
            constraints: const BoxConstraints(minHeight: YfSize.quiet),
            child: Row(
              mainAxisAlignment: MainAxisAlignment.center,
              spacing: YfSpace.s,
              children: [
                Icon(icon, size: 19, color: on ? p.onAccent : p.ink),
                Flexible(
                  child: Text(label, style: YfType.strong.copyWith(color: on ? p.onAccent : p.ink)),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
