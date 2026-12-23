import 'dart:async';

import 'package:file_picker/file_picker.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/ui/ask_keys.dart';
import 'package:yfph/ui/parts.dart';

/// Everything a step can do, in the order people look for it.
const stepKinds = <(String, String, IconData)>[
  ('keys', 'Press keys', Ph.command),
  ('app', 'Open an app', Ph.appWindow),
  ('website', 'Open a website', Ph.globe),
  ('text', 'Type text', Ph.textT),
  ('file', 'Open a file or folder', Ph.file),
  ('sound', 'Play a sound', Ph.musicNotes),
  ('media', 'Music and films', Ph.playPause),
  ('volume', 'Change the volume', Ph.speakerHigh),
  ('mixer', 'Mute an app', Ph.speakerSlash),
  ('window', 'Move the window', Ph.columns),
  ('yfph', 'Something in yfph', Ph.deviceMobile),
  ('obs', 'Something in OBS', Ph.broadcast),
  ('say', 'Show a message', Ph.chatText),
  ('wait', 'Wait', Ph.timer),
  ('lock', 'Lock the computer', Ph.lock),
  ('sleep', 'Put it to sleep', Ph.moon),
  ('script', 'Run a script', Ph.terminal),
];

const _media = {
  'play': 'Play or pause',
  'pause': 'Pause what plays',
  'next': 'Next',
  'prev': 'Previous',
  'mute': 'Sound on or off',
  'up': 'Louder',
  'down': 'Quieter',
};

const _places = {
  'left': 'Left half',
  'right': 'Right half',
  'max': 'Whole screen',
  'center': 'In the middle',
  'next': 'To the next screen',
  'min': 'Out of the way',
};

const _obs = {
  'stream': 'Stream on or off',
  'start_stream': 'Start streaming',
  'stop_stream': 'Stop streaming',
  'record': 'Record on or off',
  'start_record': 'Start recording',
  'stop_record': 'Stop recording',
};

/// What yfph itself can do.
const ownActions = <String, (String, IconData)>{
  'mute': ('Mute or unmute yfph Mic', Ph.microphoneSlash),
  'camera': ('Camera on or off', Ph.videoCamera),
  'next_camera': ('Next camera', Ph.cameraRotate),
  'ring': ('Ring my phone', Ph.bellRinging),
  'quiet': ('Quiet the phone', Ph.bellSlash),
  'quiet_off': ('Phone not quiet', Ph.bell),
  'snip': ('Cut out of the screen', Ph.crop),
  'stop_all': ('Stop everything', Ph.stop),
};

/// The roles that a step can turn on and off.
const stepRoles = [
  RoleId.camera,
  RoleId.mic,
  RoleId.pcSound,
  RoleId.phoneSound,
  RoleId.gamepad,
  RoleId.screen,
  RoleId.draw,
  RoleId.scan,
  RoleId.watch,
];

String _role(DeckStep s) =>
    (roleMetas[RoleId.values.where((r) => r.wire == s.args.str('id')).firstOrNull]?.title ??
            'a role')
        .toLowerCase();

IconData stepIcon(DeckStep s) => switch (s.kind) {
  'yfph' when const {'start', 'stop'}.contains(s.args['do']) =>
    roleMetas[RoleId.values.where((r) => r.wire == s.args.str('id')).firstOrNull]?.icon ??
        Ph.lightning,
  'yfph' when s.args['do'] == 'preset' => Ph.lightning,
  'yfph' => ownActions[s.args.str('do')]?.$2 ?? Ph.lightning,
  _ => stepKinds.where((k) => k.$1 == s.kind).firstOrNull?.$3 ?? Ph.puzzlePiece,
};

/// A step in one sentence. [presets] names the presets.
String stepText(
  DeckStep s, {
  DeviceKind? computer,
  List<Preset> presets = const [],
  List<Map<String, Object?>> plugins = const [],
}) {
  final a = s.args;
  String or(String text, String none) => text.trim().isEmpty ? none : text;
  final name = a.str('name');
  switch (s.kind) {
    case 'keys':
      final codes = [for (final c in a['codes'] as List<Object?>? ?? const []) (c! as num).toInt()];
      return codes.isEmpty ? 'Press keys' : 'Press ${keysText(codes, kind: computer)}';
    case 'app':
      return 'Open ${or(name, 'an app')}';
    case 'website':
      return 'Open ${or(a.str('url').replaceFirst(RegExp('^https?://(www.)?'), ''), 'a website')}';
    case 'text':
      final t = a.str('s').replaceAll('\n', ' ');
      return t.isEmpty ? 'Type text' : 'Type “${t.length > 28 ? '${t.substring(0, 27)}…' : t}”';
    case 'file':
      return 'Open ${or(a.str('path').split(RegExp(r'[/\\]')).last, 'a file')}';
    case 'sound':
      return 'Play ${or(name, or(a.str('id').replaceAll('_', ' '), 'a sound'))}';
    case 'media':
      return _media[a.str('k')] ?? 'Music and films';
    case 'volume':
      if (a['to'] case final num to) return 'Volume to ${(to * 100).round()}%';
      final by = a.num0('by');
      return by < 0 ? 'Quieter by ${(-by * 100).round()}%' : 'Louder by ${(by * 100).round()}%';
    case 'window':
      return 'Window: ${(_places[a.str('place')] ?? 'move').toLowerCase()}';
    case 'yfph':
      if (a.str('do') == 'preset') {
        final p = presets.where((p) => p.id == a.str('id')).firstOrNull;
        return 'Start ${p?.name ?? or(name, 'a preset')}';
      }
      if (a.str('do') == 'start') return 'Start ${_role(s)}';
      if (a.str('do') == 'stop') return 'Stop ${_role(s)}';
      return ownActions[a.str('do')]?.$1 ?? 'Something in yfph';
    case 'obs':
      return switch (a.str('do')) {
        'scene' => 'Scene ${or(name, 'in OBS')}',
        'mute' => 'Mute $name in OBS',
        final d => _obs[d] ?? 'Something in OBS',
      };
    case 'mixer':
      return '${a.yes('muted', or: true) ? 'Mute' : 'Unmute'} ${or(name, 'an app')}';
    case 'say':
      return 'Show “${a.str('s')}”';
    case 'plugin':
      return or(name, 'Something in a plugin');
    case 'wait':
      final secs = a.num0('ms') / 1000;
      final t = secs == secs.roundToDouble() ? '${secs.round()}' : secs.toStringAsFixed(1);
      return 'Wait $t ${t == '1' ? 'second' : 'seconds'}';
    case 'lock':
      return 'Lock the computer';
    case 'sleep':
      return 'Put it to sleep';
    case 'script':
      return 'Run ${or(a.str('path').split(RegExp(r'[/\\]')).last, 'a script')}';
    default:
      return s.kind;
  }
}

/// Asks what to do, and then for what it needs. Null when it was closed.
Future<DeckStep?> askStep(
  BuildContext context,
  WidgetRef ref, {
  List<Map<String, Object?>> plugins = const [],
}) async {
  final kind = await showYfSheet<Object>(
    context,
    builder: (context) => _Scroll(
      title: 'What should it do?',
      children: [
        for (final (k, title, icon) in stepKinds)
          YfRow(icon: icon, title: title, onTap: () => Navigator.of(context).pop(k)),
        for (final p in plugins)
          if (p.yes('runs'))
            for (final s in p.maps('steps'))
              YfRow(
                icon: iconByName(s.str('icon', 'puzzlePiece')),
                title: s.str('name'),
                detail: p.str('name'),
                onTap: () => Navigator.of(context).pop(
                  DeckStep(
                    kind: 'plugin',
                    args: {'plugin': p['id'], 'step': s['id'], 'name': s.str('name')},
                  ),
                ),
              ),
      ],
    ),
  );
  if (kind is DeckStep) return kind;
  if (kind == null || !context.mounted) return null;
  return editStep(context, ref, DeckStep(kind: '$kind'));
}

/// Asks for what a step needs. Null when it was closed.
Future<DeckStep?> editStep(BuildContext context, WidgetRef ref, DeckStep s) async {
  final core = ref.read(coreProvider);
  final now = core.now;
  final here = now.me.kind.isComputer;
  final computer = here
      ? now.me.kind
      : now.devices.where((d) => d.kind.isComputer && d.active).firstOrNull?.kind;
  DeckStep made(Map<String, Object?> args) => DeckStep(kind: s.kind, args: args);
  Future<DeckStep?> choose(String title, List<(Map<String, Object?>, String, IconData)> all) =>
      showYfSheet<DeckStep>(
        context,
        builder: (context) => _Scroll(
          title: title,
          children: [
            for (final (args, text, icon) in all)
              YfRow(icon: icon, title: text, onTap: () => Navigator.of(context).pop(made(args))),
          ],
        ),
      );
  switch (s.kind) {
    case 'keys':
      final got = await askKeys(
        context,
        title: 'Which keys?',
        named: false,
        codes: [for (final c in s.args['codes'] as List<Object?>? ?? const []) (c! as num).toInt()],
        kind: computer,
      );
      return got == null || got.codes.isEmpty ? null : made({'codes': got.codes});
    case 'app':
      return showYfSheet<DeckStep>(
        context,
        builder: (_) => _PickApp(core: core, now: s.args.str('name')),
      );
    case 'website':
      final url = await askText(
        context,
        title: 'Which website?',
        yes: 'Done',
        start: s.args.str('url'),
        hint: 'example.com',
        max: 2000,
        keyboard: TextInputType.url,
      );
      if (url == null) return null;
      return made({'url': url.contains('://') ? url : 'https://$url'});
    case 'text':
      final t = await askText(
        context,
        title: 'What should it type?',
        yes: 'Done',
        start: s.args.str('s'),
        max: 4000,
        lines: 4,
        keyboard: TextInputType.multiline,
      );
      return t == null ? null : made({'s': t});
    case 'file' || 'script':
      final what = s.kind == 'file' ? 'file' : 'script';
      if (here) {
        final f = await FilePicker.pickFile(dialogTitle: 'Choose a $what');
        return f?.path == null ? null : made({'path': f!.path});
      }
      final path = await askText(
        context,
        title: 'Where is the $what?',
        yes: 'Done',
        start: s.args.str('path'),
        hint: computer == DeviceKind.windows ? r'C:\Users\me\file' : '/home/me/file',
        max: 1000,
      );
      return path == null ? null : made({'path': path});
    case 'media':
      return choose('Music and films', [
        for (final e in _media.entries)
          (
            {'k': e.key},
            e.value,
            switch (e.key) {
              'next' => Ph.skipForward,
              'prev' => Ph.skipBack,
              'mute' => Ph.speakerSlash,
              'pause' => Ph.pause,
              'up' => Ph.speakerHigh,
              'down' => Ph.speakerLow,
              _ => Ph.playPause,
            },
          ),
      ]);
    case 'volume':
      return showYfSheet<DeckStep>(context, builder: (_) => _PickVolume(now: s.args));
    case 'sound':
      return showYfSheet<DeckStep>(context, builder: (_) => const _PickSound());
    case 'window':
      return choose('Where to?', [
        for (final e in _places.entries) ({'place': e.key}, e.value, Ph.columns),
      ]);
    case 'yfph':
      return choose('Something in yfph', [
        for (final r in stepRoles) ...[
          ({'do': 'start', 'id': r.wire}, 'Start ${roleMetas[r]!.title}', roleMetas[r]!.icon),
          ({'do': 'stop', 'id': r.wire}, 'Stop ${roleMetas[r]!.title}', Ph.stop),
        ],
        for (final e in ownActions.entries) ({'do': e.key}, e.value.$1, e.value.$2),
        for (final p in now.presets)
          ({'do': 'preset', 'id': p.id, 'name': p.name}, 'Start ${p.name}', iconByName(p.icon)),
      ]);
    case 'mixer':
      final app = await editStep(context, ref, DeckStep(kind: 'app', args: s.args));
      if (app == null || !context.mounted) return null;
      final name = app.args.str('name');
      return choose(name, [
        ({'name': name, 'muted': true}, 'Mute it', Ph.speakerSlash),
        ({'name': name, 'muted': false}, 'Unmute it', Ph.speakerHigh),
      ]);
    case 'say':
      final t = await askText(
        context,
        title: 'What should it say?',
        yes: 'Done',
        start: s.args.str('s'),
        max: 120,
      );
      return t == null ? null : made({'s': t});
    case 'obs':
      return showYfSheet<DeckStep>(context, builder: (_) => _PickObs(core: core));
    case 'wait':
      return choose('How long?', [
        for (final ms in const [300, 500, 1000, 2000, 3000, 5000, 10000, 30000, 60000])
          ({'ms': ms}, stepText(DeckStep(kind: 'wait', args: {'ms': ms})).substring(5), Ph.timer),
      ]);
    default:
      return s;
  }
}

class _Scroll extends StatelessWidget {
  const _Scroll({required this.title, required this.children, this.top});

  final String title;
  final List<Widget> children;
  final Widget? top;

  @override
  Widget build(BuildContext context) => ConstrainedBox(
    constraints: BoxConstraints(maxHeight: MediaQuery.sizeOf(context).height * .7),
    child: Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.m,
      children: [
        Text(title, style: YfType.heading.copyWith(color: context.yf.ink)),
        ?top,
        Flexible(
          child: SingleChildScrollView(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              spacing: YfSpace.xs,
              children: children,
            ),
          ),
        ),
      ],
    ),
  );
}

/// Every app of the computer, or a name that is typed.
class _PickApp extends StatefulWidget {
  const _PickApp({required this.core, required this.now});

  final CoreApi core;
  final String now;

  @override
  State<_PickApp> createState() => _PickAppState();
}

class _PickAppState extends State<_PickApp> {
  late final _name = TextEditingController(text: widget.now);
  List<String>? _apps;

  @override
  void initState() {
    super.initState();
    unawaited(_load());
  }

  @override
  void dispose() {
    _name.dispose();
    super.dispose();
  }

  Future<void> _load() async {
    List<String> all;
    try {
      final v = await widget.core.ask('apps.list');
      all = [for (final a in v.maps('apps')) a.str('name')];
    } on AppFailure {
      all = const [];
    }
    if (mounted) setState(() => _apps = all);
  }

  void _take(String name) =>
      Navigator.of(context).pop(DeckStep(kind: 'app', args: {'name': name.trim()}));

  @override
  Widget build(BuildContext context) => ValueListenableBuilder(
    valueListenable: _name,
    builder: (context, v, _) {
      final typed = v.text.trim().toLowerCase();
      final apps = _apps;
      final found = [
        for (final a in apps ?? const <String>[])
          if (a.toLowerCase().contains(typed)) a,
      ];
      return _Scroll(
        title: 'Which app?',
        top: TextField(
          controller: _name,
          decoration: const InputDecoration(
            prefixIcon: Icon(Ph.magnifyingGlass),
            hintText: 'Name of the app',
          ),
          onSubmitted: (s) => s.trim().isEmpty ? null : _take(s),
          onTapOutside: (_) => FocusScope.of(context).unfocus(),
        ),
        children: [
          if (apps == null) const Center(child: CircularProgressIndicator()),
          for (final a in found.take(200))
            YfRow(icon: iconForApp(a), title: a, onTap: () => _take(a)),
          if (typed.isNotEmpty && !found.any((a) => a.toLowerCase() == typed))
            YfRow(
              icon: Ph.appWindow,
              title: 'Open “${v.text.trim()}”',
              detail: 'As you typed it',
              onTap: () => _take(v.text),
            ),
        ],
      );
    },
  );
}

class _PickVolume extends StatefulWidget {
  const _PickVolume({required this.now});

  final Map<String, Object?> now;

  @override
  State<_PickVolume> createState() => _PickVolumeState();
}

class _PickVolumeState extends State<_PickVolume> {
  late var _how = widget.now['to'] is num
      ? 'to'
      : widget.now.num0('by', 1) < 0
      ? 'down'
      : 'up';
  late var _much = (widget.now.num0(_how == 'to' ? 'to' : 'by', .05) * 100).abs().toDouble();

  @override
  Widget build(BuildContext context) => Column(
    mainAxisSize: MainAxisSize.min,
    crossAxisAlignment: CrossAxisAlignment.stretch,
    spacing: YfSpace.l,
    children: [
      Text('Change the volume', style: YfType.heading.copyWith(color: context.yf.ink)),
      YfSegmented<String>(
        values: const ['up', 'down', 'to'],
        labels: const ['Louder', 'Quieter', 'Exactly'],
        value: _how,
        onChanged: (v) => setState(() {
          _how = v;
          _much = v == 'to' ? 50 : 5;
        }),
      ),
      LiveSlider(
        key: ValueKey(_how == 'to'),
        icon: Ph.speakerHigh,
        label: _how == 'to' ? 'To' : 'By',
        labelWidth: 40,
        min: _how == 'to' ? 0 : 1,
        max: _how == 'to' ? 100 : 30,
        value: _much,
        onChanged: (v) => setState(() => _much = v),
      ),
      YfPrimaryButton(
        label: 'Done',
        onTap: () {
          final v = _much.round() / 100;
          Navigator.of(context).pop(
            DeckStep(
              kind: 'volume',
              args: _how == 'to' ? {'to': v} : {'by': _how == 'up' ? v : -v},
            ),
          );
        },
      ),
    ],
  );
}

class _PickSound extends ConsumerWidget {
  const _PickSound();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final v = ref.watch(topicProvider('sounds'));
    return _Scroll(
      title: 'Which sound?',
      children: [
        if (ref.watch(reachableProvider) == null)
          const Text('Connect the computer to see its sounds.')
        else if (v == null)
          const Center(child: CircularProgressIndicator()),
        for (final s in v?.maps('pads') ?? const <Map<String, Object?>>[])
          YfRow(
            icon: iconByName(s.str('icon')),
            title: s.str('label'),
            detail: s.str('page'),
            onTap: () =>
                Navigator.of(context)
                    .pop(DeckStep(kind: 'sound', args: {'id': s['id'], 'name': s.str('label')})),
          ),
      ],
    );
  }
}

class _PickObs extends StatefulWidget {
  const _PickObs({required this.core});

  final CoreApi core;

  @override
  State<_PickObs> createState() => _PickObsState();
}

class _PickObsState extends State<_PickObs> {
  Map<String, Object?>? _has;
  String? _why;

  @override
  void initState() {
    super.initState();
    unawaited(_load());
  }

  Future<void> _load() async {
    setState(() => _why = null);
    try {
      final v = await widget.core.ask('deck.obs');
      if (mounted) setState(() => _has = v);
    } on AppFailure catch (f) {
      if (mounted) setState(() => _why = f.message);
    }
  }

  Future<void> _typed(String what, String title) async {
    final name = await askText(context, title: title, yes: 'Done', max: 80);
    if (name != null && mounted) _take(what, name);
  }

  void _take(String what, [String? name]) =>
      Navigator.of(context).pop(DeckStep(kind: 'obs', args: {'do': what, 'name': ?name}));

  @override
  Widget build(BuildContext context) {
    List<Object?> list(String k) => _has?[k] as List<Object?>? ?? const [];
    return _Scroll(
      title: 'Something in OBS',
      children: [
        for (final e in _obs.entries)
          YfRow(
            icon: e.key.contains('record') ? Ph.record : Ph.broadcast,
            title: e.value,
            onTap: () => _take(e.key),
          ),
        if (_why != null) ...[
          YfRow(
            icon: Ph.info,
            title: 'Scenes and sounds are not here',
            detail: _why,
            trailing: InlineButton(label: 'Look again', onTap: () => unawaited(_load())),
          ),
          YfRow(
            icon: Ph.filmSlate,
            title: 'Type the name of a scene',
            onTap: () => unawaited(_typed('scene', 'Which scene?')),
          ),
          YfRow(
            icon: Ph.speakerSlash,
            title: 'Type the name of a sound to mute',
            onTap: () => unawaited(_typed('mute', 'Which sound?')),
          ),
        ] else if (_has == null)
          const Center(child: CircularProgressIndicator()),
        for (final s in list('scenes'))
          YfRow(icon: Ph.filmSlate, title: 'Scene $s', onTap: () => _take('scene', '$s')),
        for (final s in list('inputs'))
          YfRow(icon: Ph.speakerSlash, title: 'Mute $s', onTap: () => _take('mute', '$s')),
      ],
    );
  }
}

/// Steps in their order. Tap one to change it, drag it to another place.
class StepList extends ConsumerWidget {
  const StepList({
    super.key,
    required this.steps,
    required this.onChanged,
    this.add = 'Add a step',
    this.plugins,
  });

  final List<DeckStep> steps;
  final ValueChanged<List<DeckStep>> onChanged;
  final String add;

  /// The plugins of the computer, when the page has them already.
  final List<Map<String, Object?>>? plugins;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final p = context.yf;
    final s = ref.live;
    final plugins = this.plugins ?? ref.watch(topicProvider('auto'))?.maps('plugins') ?? const [];
    final computer = s.me.kind.isComputer
        ? s.me.kind
        : s.devices.where((d) => d.kind.isComputer && d.active).firstOrNull?.kind;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.s,
      children: [
        if (steps.isNotEmpty)
          ReorderableListView.builder(
            shrinkWrap: true,
            primary: false,
            physics: const NeverScrollableScrollPhysics(),
            buildDefaultDragHandles: false,
            itemCount: steps.length,
            onReorderItem: (from, to) {
              final next = [...steps];
              next.insert(to, next.removeAt(from));
              onChanged(next);
            },
            proxyDecorator: (child, _, _) =>
                Material(type: MaterialType.transparency, child: child),
            itemBuilder: (context, i) => Padding(
              key: ValueKey('$i ${steps[i].kind}'),
              padding: const EdgeInsets.symmetric(vertical: YfSpace.xs),
              child: Row(
                children: [
                  Expanded(
                    child: YfRow(
                      icon: stepIcon(steps[i]),
                      title:
                          '${i + 1}  ${stepText(steps[i], computer: computer, presets: s.presets, plugins: plugins)}',
                      trailing: const SizedBox.shrink(),
                      onTap: const {'lock', 'sleep', 'plugin'}.contains(steps[i].kind)
                          ? null
                          : () async {
                              final got = await editStep(context, ref, steps[i]);
                              if (got != null) onChanged([...steps]..[i] = got);
                            },
                    ),
                  ),
                  YfIconButton(
                    icon: Ph.x,
                    label: 'Remove step ${i + 1}',
                    onTap: () => onChanged([...steps]..removeAt(i)),
                  ),
                  if (steps.length > 1)
                    ReorderableDragStartListener(
                      index: i,
                      child: SizedBox(
                        width: 32,
                        height: YfSize.minTap,
                        child: Icon(Ph.dotsSixVertical, size: 20, color: p.inkFaint),
                      ),
                    ),
                ],
              ),
            ),
          ),
        YfQuietButton(
          label: add,
          icon: Ph.plus,
          onTap: () async {
            final got = await askStep(context, ref, plugins: plugins);
            if (got != null) onChanged([...steps, got]);
          },
        ),
      ],
    );
  }
}
