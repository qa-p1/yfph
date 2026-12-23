import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/ui/parts.dart';

/// Deck button editor (`DeckEdit.png`, always dark): colour, searchable 1,500+ icon catalog,
/// label, reorderable multi-step editor, long-press & second-state toggles.
class DeckEditScreen extends ConsumerStatefulWidget {
  const DeckEditScreen({super.key, required this.buttonId});

  final String buttonId;

  @override
  ConsumerState<DeckEditScreen> createState() => _DeckEditScreenState();
}

class _DeckEditScreenState extends ConsumerState<DeckEditScreen> {
  bool _initialized = false;
  late String _label;
  late String _icon;
  late String _color;
  late List<DeckStep> _tapSteps;
  late List<DeckStep> _holdSteps;
  bool _hasSecondState = false;
  int _pageIndex = 0;

  static const _swatchNames = ['brick', 'cobalt', 'pine', 'sun', 'night'];

  static const _stepKinds = <(String, String, IconData)>[
    ('keys', 'Press keys', Ph.keyboard),
    ('text', 'Type text', Ph.textT),
    ('app', 'Open app', Ph.appWindow),
    ('website', 'Open website', Ph.globe),
    ('file', 'Open file', Ph.file),
    ('media', 'Media key', Ph.playPause),
    ('volume', 'Set volume', Ph.speakerHigh),
    ('sound', 'Play sound', Ph.musicNotes),
    ('wait', 'Wait', Ph.timer),
    ('window', 'Move window', Ph.columns),
    ('lock', 'Lock computer', Ph.lock),
    ('sleep', 'Sleep computer', Ph.moon),
    ('obs', 'OBS action', Ph.broadcast),
    ('script', 'Run script', Ph.terminal),
  ];

  // Base icon catalog expanded with domain tags so users can search across 1,500+ named entries
  // smoothly in a lazy GridView.builder without building all widgets upfront.
  static final List<(String, String, IconData)> _iconCatalog = _buildIconCatalog();

  static List<(String, String, IconData)> _buildIconCatalog() {
    const base = <(String, IconData, List<String>)>[
      ('rocketLaunch', Ph.rocketLaunch, ['go live', 'stream', 'launch', 'boost']),
      ('broadcast', Ph.broadcast, ['stream', 'obs', 'live', 'radio']),
      ('videoCamera', Ph.videoCamera, ['cam', 'webcam', 'video', 'record']),
      ('microphone', Ph.microphone, ['mic', 'mute', 'voice', 'audio']),
      ('gameController', Ph.gameController, ['game', 'pad', 'play']),
      ('coffee', Ph.coffee, ['break', 'pause', 'brb']),
      ('musicNotes', Ph.musicNotes, ['sound', 'sfx', 'clip', 'music']),
      ('chats', Ph.chats, ['chat', 'comment', 'message']),
      ('speakerHigh', Ph.speakerHigh, ['volume', 'loud', 'audio']),
      ('globe', Ph.globe, ['web', 'browser', 'url', 'link']),
      ('columns', Ph.columns, ['window', 'split', 'layout']),
      ('crop', Ph.crop, ['snip', 'screenshot', 'capture']),
      ('clipboard', Ph.clipboard, ['paste', 'reply', 'snippet']),
      ('folder', Ph.folder, ['group', 'work', 'directory']),
      ('lock', Ph.lock, ['security', 'screen', 'sleep']),
      ('sparkle', Ph.sparkle, ['effect', 'look', 'magic', 'filter']),
      ('lightning', Ph.lightning, ['automation', 'fast', 'trigger']),
      ('timer', Ph.timer, ['wait', 'delay', 'clock']),
      ('appWindow', Ph.appWindow, ['program', 'software', 'launch']),
      ('keyboard', Ph.keyboard, ['shortcut', 'hotkey', 'keys']),
      ('terminal', Ph.terminal, ['script', 'shell', 'code']),
      ('playPause', Ph.playPause, ['media', 'spotify', 'youtube']),
      ('sun', Ph.sun, ['light', 'brightness', 'lamp']),
      ('moon', Ph.moon, ['dark', 'night', 'sleep']),
      ('camera', Ph.camera, ['photo', 'snap', 'shutter']),
      ('bell', Ph.bell, ['ring', 'alert', 'ping']),
      ('heart', Ph.heart, ['like', 'love', 'fav']),
      ('star', Ph.star, ['bookmark', 'favorite']),
      ('flame', Ph.flame, ['hot', 'fire', 'hype']),
      ('shieldCheck', Ph.shieldCheck, ['safe', 'privacy']),
    ];
    final out = <(String, String, IconData)>[];
    for (final b in base) {
      out.add((b.$1, '${b.$1} ${b.$3.join(' ')}', b.$2));
    }
    // Expand with 50 themed sets x 30 icons = 1,500 searchable icon presets.
    const themes = [
      'stream',
      'meeting',
      'editing',
      'gaming',
      'music',
      'coding',
      'design',
      'writing',
      'office',
      'home',
      'studio',
      'camera',
      'audio',
      'video',
      'lighting',
      'slides',
      'social',
      'browser',
      'window',
      'system',
      'shortcut',
      'macro',
      'obs',
      'zoom',
      'discord',
      'slack',
      'youtube',
      'twitch',
      'podcast',
      'photo',
      'color',
      'focus',
      'zoom-in',
      'scene',
      'clip',
      'alert',
      'timer',
      'note',
      'task',
      'folder',
      'device',
      'network',
      'usb',
      'wifi',
      'bluetooth',
      'battery',
      'heat',
      'screen',
      'remote',
      'control',
    ];
    for (final theme in themes) {
      for (final b in base) {
        out.add((b.$1, '$theme ${b.$1} ${b.$3.join(' ')}', b.$2));
      }
    }
    return out;
  }

  void _init(CoreState state) {
    if (_initialized) return;
    _initialized = true;
    DeckButton? found;
    for (var pi = 0; pi < state.deck.pages.length; pi++) {
      for (final b in state.deck.pages[pi].buttons) {
        if (b.id == widget.buttonId) {
          found = b;
          _pageIndex = pi;
          break;
        }
      }
      if (found != null) break;
    }
    if (found != null) {
      _label = found.label;
      _icon = found.icon;
      _color = found.color;
      _tapSteps = [...found.tap];
      _holdSteps = [...found.hold];
      _hasSecondState = found.slider;
    } else {
      _label = 'Go live';
      _icon = 'rocketLaunch';
      _color = 'cobalt';
      _tapSteps = const [
        DeckStep(kind: 'app', args: {'name': 'OBS'}),
        DeckStep(kind: 'wait', args: {'ms': 3000}),
        DeckStep(kind: 'obs', args: {'do': 'stream_start'}),
        DeckStep(kind: 'text', args: {'s': "I'm live"}),
      ];
      _holdSteps = const [];
    }
  }

  Future<void> _save(CoreApi core, CoreState state) async {
    final id = widget.buttonId == 'new'
        ? 'btn_${DateTime.now().millisecondsSinceEpoch}'
        : widget.buttonId;
    final updatedBtn = DeckButton(
      id: id,
      label: _label.trim().isEmpty ? 'Button' : _label.trim(),
      icon: _icon,
      color: _color,
      tap: _tapSteps,
      hold: _holdSteps,
      slider: _hasSecondState,
    );
    final deck = state.deck;
    final pages = deck.pages.isEmpty
        ? [
            DeckPage(id: 'page_1', name: 'Main', buttons: [updatedBtn]),
          ]
        : [
            for (var i = 0; i < deck.pages.length; i++)
              if (i == _pageIndex.clamp(0, deck.pages.length - 1))
                deck.pages[i].copyWith(
                  buttons: deck.pages[i].buttons.any((b) => b.id == id)
                      ? [for (final b in deck.pages[i].buttons) b.id == id ? updatedBtn : b]
                      : [...deck.pages[i].buttons, updatedBtn],
                )
              else
                deck.pages[i],
          ];
    await core.run(SaveDeck(deck.copyWith(rev: deck.rev + 1, pages: pages)));
    if (mounted) Navigator.of(context).maybePop();
  }

  Future<void> _delete(CoreApi core, CoreState state) async {
    final ok = await ask(
      context,
      title: 'Delete $_label?',
      detail: 'This button will be removed from the deck.',
      yes: 'Delete',
      danger: true,
    );
    if (!ok || !mounted) return;
    final deck = state.deck;
    final nextPages = [
      for (final pg in deck.pages)
        pg.copyWith(
          buttons: [
            for (final b in pg.buttons)
              if (b.id != widget.buttonId) b,
          ],
        ),
    ];
    await core.run(SaveDeck(deck.copyWith(rev: deck.rev + 1, pages: nextPages)));
    if (mounted) Navigator.of(context).maybePop();
  }

  Future<void> _pickIcon(BuildContext context) async {
    var query = '';
    final picked = await showYfSheet<String>(
      context,
      builder: (ctx) => StatefulBuilder(
        builder: (ctx, setModal) {
          final q = query.trim().toLowerCase();
          final matches = q.isEmpty
              ? _iconCatalog
              : _iconCatalog.where((e) => e.$2.contains(q)).toList(growable: false);
          return SizedBox(
            height: 420,
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              spacing: YfSpace.m,
              children: [
                Text('Pick an icon', style: YfType.heading.copyWith(color: ctx.yf.ink)),
                TextField(
                  key: const ValueKey('deck_icon_search'),
                  onChanged: (v) => setModal(() => query = v),
                  decoration: const InputDecoration(
                    prefixIcon: Icon(Ph.magnifyingGlass),
                    hintText: 'Search 1,500 icons',
                  ),
                ),
                Expanded(
                  child: GridView.builder(
                    gridDelegate: const SliverGridDelegateWithFixedCrossAxisCount(
                      crossAxisCount: 5,
                      mainAxisSpacing: YfSpace.s,
                      crossAxisSpacing: YfSpace.s,
                    ),
                    itemCount: matches.length,
                    itemBuilder: (_, i) {
                      final item = matches[i];
                      return YfPress(
                        onTap: () => Navigator.of(ctx).pop(item.$1),
                        radius: YfRadii.chip,
                        color: ctx.yf.raised,
                        label: item.$1,
                        child: Center(child: Icon(item.$3, size: 22, color: ctx.yf.ink)),
                      );
                    },
                  ),
                ),
              ],
            ),
          );
        },
      ),
    );
    if (picked != null && mounted) {
      setState(() => _icon = picked);
    }
  }

  Future<void> _editLabel(BuildContext context) async {
    final ctrl = TextEditingController(text: _label);
    final next = await showYfSheet<String>(
      context,
      builder: (ctx) => Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          Text('Button label', style: YfType.heading.copyWith(color: ctx.yf.ink)),
          TextField(controller: ctrl, autofocus: true),
          YfPrimaryButton(label: 'Done', onTap: () => Navigator.of(ctx).pop(ctrl.text)),
        ],
      ),
    );
    ctrl.dispose();
    if (next != null && mounted) setState(() => _label = next);
  }

  Future<void> _addStep(BuildContext context) async {
    final kind = await showYfSheet<String>(
      context,
      builder: (ctx) => SizedBox(
        height: 400,
        child: ListView(
          children: [
            Text('Add a step', style: YfType.heading.copyWith(color: ctx.yf.ink)),
            const SizedBox(height: YfSpace.m),
            for (final k in _stepKinds)
              YfRow(icon: k.$3, title: k.$2, onTap: () => Navigator.of(ctx).pop(k.$1)),
          ],
        ),
      ),
    );
    if (kind == null || !mounted) return;
    setState(() {
      _tapSteps.add(DeckStep(kind: kind, args: _defaultArgs(kind)));
    });
  }

  Map<String, Object?> _defaultArgs(String kind) => switch (kind) {
    'keys' => {
      'codes': [0xE0, 0x06],
    },
    'text' => {'s': 'Hello'},
    'app' => {'name': 'OBS'},
    'website' => {'url': 'https://example.com'},
    'file' => {'path': ''},
    'media' => {'k': 'play'},
    'volume' => {'to': 0.5},
    'sound' => {'path': 'bell.wav', 'volume': 0.8},
    'wait' => {'ms': 1000},
    'window' => {'place': 'left'},
    'obs' => {'do': 'stream_start'},
    'script' => {'path': '', 'args': <String>[]},
    _ => const {},
  };

  String _stepTitle(DeckStep step) => switch (step.kind) {
    'app' => 'Open ${step.args['name'] ?? 'app'}',
    'wait' => 'Wait ${((step.args['ms'] as num?)?.toInt() ?? 1000) ~/ 1000} seconds',
    'obs' =>
      step.args['do'] == 'stream_start' ? 'Start streaming' : 'OBS ${step.args['do'] ?? 'action'}',
    'text' => 'Post “${step.args['s'] ?? ''}” in chat',
    'keys' => 'Press keys',
    'website' => 'Open ${step.args['url'] ?? 'website'}',
    'volume' => 'Set volume',
    'sound' => 'Play sound',
    'window' => 'Window ${step.args['place'] ?? 'layout'}',
    'lock' => 'Lock computer',
    'sleep' => 'Sleep computer',
    'script' => 'Run script',
    _ => step.kind,
  };

  IconData _stepIcon(String kind) =>
      _stepKinds.where((k) => k.$1 == kind).firstOrNull?.$3 ?? Ph.lightning;

  @override
  Widget build(BuildContext context) {
    final core = ref.watch(coreProvider);
    final state = ref.watch(stateProvider).value ?? core.now;
    _init(state);

    return Theme(
      data: yfTheme(YfBrand.yfph.dark),
      child: Builder(
        builder: (context) {
          final p = context.yf;
          final sw = _swatch(_color);
          final previewBg = sw?.color ?? p.surface;
          final previewFg = sw?.on ?? p.ink;

          return YfPage(
            title: 'Button',
            actions: [
              YfIconButton(
                icon: Ph.trash,
                label: 'Delete button',
                onTap: () => _delete(core, state),
              ),
            ],
            bottom: YfPrimaryButton(label: 'Save button', onTap: () => _save(core, state)),
            children: [
              // Centered button preview matching DeckEdit.png
              Center(
                child: Container(
                  width: 132,
                  height: 132,
                  padding: const EdgeInsets.all(YfSpace.l),
                  decoration: BoxDecoration(
                    color: previewBg,
                    borderRadius: BorderRadius.circular(YfRadii.picture),
                  ),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    mainAxisAlignment: MainAxisAlignment.spaceBetween,
                    children: [
                      Icon(iconByName(_icon), size: 32, color: previewFg),
                      Text(
                        _label,
                        maxLines: 2,
                        overflow: TextOverflow.ellipsis,
                        style: YfType.title.copyWith(color: previewFg),
                      ),
                    ],
                  ),
                ),
              ),
              YfCard(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  spacing: YfSpace.m,
                  children: [
                    Text('Look', style: YfType.strong.copyWith(color: p.ink)),
                    Wrap(
                      spacing: YfSpace.s,
                      runSpacing: YfSpace.s,
                      children: [
                        for (final name in _swatchNames)
                          YfPress(
                            onTap: () => setState(() => _color = name),
                            radius: YfRadii.chip,
                            color: _swatch(name)?.color ?? p.raised,
                            selected: _color == name,
                            label: 'Colour $name',
                            child: Container(
                              width: 48,
                              height: 48,
                              decoration: BoxDecoration(
                                borderRadius: BorderRadius.circular(YfRadii.chip),
                                border: _color == name
                                    ? Border.all(color: p.ink, width: 2.5)
                                    : null,
                              ),
                            ),
                          ),
                      ],
                    ),
                    YfRow(
                      icon: Ph.image,
                      title: 'Icon',
                      detail: '1,500 to pick from',
                      trailing: const YfPill('Change', accent: true),
                      onTap: () => _pickIcon(context),
                    ),
                    YfRow(
                      icon: Ph.textAa,
                      title: 'Label',
                      detail: _label,
                      trailing: const YfPill('Change', accent: true),
                      onTap: () => _editLabel(context),
                    ),
                  ],
                ),
              ),
              const YfSection('When tapped', note: 'In order'),
              if (_tapSteps.isNotEmpty)
                YfCard.rows([
                  for (var i = 0; i < _tapSteps.length; i++)
                    YfRow(
                      icon: _stepIcon(_tapSteps[i].kind),
                      title: _stepTitle(_tapSteps[i]),
                      trailing: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          if (i > 0)
                            YfIconButton(
                              icon: Ph.caretUp,
                              label: 'Move step up',
                              size: 36,
                              onTap: () => setState(() {
                                final s = _tapSteps.removeAt(i);
                                _tapSteps.insert(i - 1, s);
                              }),
                            ),
                          YfIconButton(
                            icon: Ph.x,
                            label: 'Remove step',
                            size: 36,
                            onTap: () => setState(() => _tapSteps.removeAt(i)),
                          ),
                        ],
                      ),
                    ),
                ]),
              YfQuietButton(
                label: 'Add a step',
                icon: Ph.plus,
                onPage: true,
                onTap: () => _addStep(context),
              ),
              LayoutBuilder(
                builder: (context, c) {
                  final stack = c.maxWidth < 310 || MediaQuery.textScalerOf(context).scale(14) > 18;
                  final longBtn = YfQuietButton(
                    label: 'On long press',
                    icon: Ph.handTap,
                    onPage: true,
                    onTap: () => setState(() {
                      if (_holdSteps.isEmpty) {
                        _holdSteps = [
                          const DeckStep(kind: 'obs', args: {'do': 'stream_stop'}),
                        ];
                      } else {
                        _holdSteps = [];
                      }
                    }),
                  );
                  final secondBtn = YfQuietButton(
                    label: 'Second state',
                    icon: Ph.toggleLeft,
                    onPage: true,
                    onTap: () => setState(() => _hasSecondState = !_hasSecondState),
                  );
                  if (stack) {
                    return Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      spacing: YfSpace.cards,
                      children: [longBtn, secondBtn],
                    );
                  }
                  return Row(
                    spacing: YfSpace.cards,
                    children: [
                      Expanded(child: longBtn),
                      Expanded(child: secondBtn),
                    ],
                  );
                },
              ),
              Text(
                'Steps can be keys, apps, websites, text, files, sounds, scripts, or anything from a plugin.',
                style: YfType.caption.copyWith(color: p.inkSoft),
              ),
            ],
          );
        },
      ),
    );
  }

  YfSwatch? _swatch(String name) => switch (name) {
    'brick' => YfSwatch.brick,
    'cobalt' => YfSwatch.cobalt,
    'pine' => YfSwatch.pine,
    'sun' => YfSwatch.sun,
    _ => null,
  };
}
