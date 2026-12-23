import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/ui/parts.dart';

/// Computer Deck visual editor (`PCDeck.png`): drag-and-drop buttons/folders/steps + full keyboard control.
class PcDeckScreen extends ConsumerStatefulWidget {
  const PcDeckScreen({super.key});

  @override
  ConsumerState<PcDeckScreen> createState() => _PcDeckScreenState();
}

class _PcDeckScreenState extends ConsumerState<PcDeckScreen> {
  int _pageIdx = 0;
  int _selectedBtnIdx = 0;
  bool _showOnObs = true;

  static const _paletteActions = <(String, String, IconData)>[
    ('keys', 'Keys', Ph.command),
    ('app', 'App', Ph.appWindow),
    ('website', 'Website', Ph.globe),
    ('text', 'Text', Ph.textT),
    ('file', 'File', Ph.file),
    ('sound', 'Sound', Ph.musicNotes),
    ('script', 'Script', Ph.terminal),
    ('volume', 'Volume', Ph.speakerHigh),
    ('window', 'Window layout', Ph.columns),
    ('obs', 'Plugin', Ph.puzzlePiece),
  ];

  void _swapOrFolder(
    CoreApi core,
    Deck deck,
    int pageIdx,
    int from,
    int to, {
    bool makeFolder = false,
  }) {
    if (from == to || pageIdx >= deck.pages.length) return;
    final page = deck.pages[pageIdx];
    if (from < 0 || from >= page.buttons.length || to < 0 || to >= page.buttons.length) return;
    final nextBtns = [...page.buttons];
    if (makeFolder) {
      final dragged = nextBtns.removeAt(from);
      final targetIdx = to > from ? to - 1 : to;
      final target = nextBtns[targetIdx];
      nextBtns[targetIdx] = target.copyWith(folder: [...?target.folder, dragged]);
    } else {
      final moved = nextBtns.removeAt(from);
      nextBtns.insert(to, moved);
    }
    final nextPages = [
      for (var i = 0; i < deck.pages.length; i++)
        i == pageIdx ? page.copyWith(buttons: nextBtns) : deck.pages[i],
    ];
    core.run(SaveDeck(deck.copyWith(rev: deck.rev + 1, pages: nextPages)));
    setState(() => _selectedBtnIdx = to.clamp(0, nextBtns.length - 1));
  }

  void _addStepToButton(CoreApi core, Deck deck, int pageIdx, int btnIdx, String kind) {
    if (pageIdx >= deck.pages.length) return;
    final page = deck.pages[pageIdx];
    if (btnIdx >= page.buttons.length) return;
    final btn = page.buttons[btnIdx];
    final updated = btn.copyWith(
      tap: [
        ...btn.tap,
        DeckStep(kind: kind),
      ],
    );
    final nextPages = [
      for (var i = 0; i < deck.pages.length; i++)
        i == pageIdx
            ? page.copyWith(
                buttons: [
                  for (var j = 0; j < page.buttons.length; j++)
                    j == btnIdx ? updated : page.buttons[j],
                ],
              )
            : deck.pages[i],
    ];
    core.run(SaveDeck(deck.copyWith(rev: deck.rev + 1, pages: nextPages)));
  }

  @override
  Widget build(BuildContext context) {
    final core = ref.watch(coreProvider);
    final state = ref.watch(stateProvider).value ?? core.now;
    final p = context.yf;

    final deck = state.deck;
    final pages = deck.pages;
    final safePage = pages.isEmpty ? 0 : _pageIdx.clamp(0, pages.length - 1);
    final page = pages.isEmpty ? null : pages[safePage];
    final buttons = page?.buttons ?? const <DeckButton>[];
    final safeBtn = buttons.isEmpty ? 0 : _selectedBtnIdx.clamp(0, buttons.length - 1);
    final selected = buttons.isEmpty ? null : buttons[safeBtn];

    final gridCard = Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.m,
      children: [
        // Page tabs + New page
        Wrap(
          spacing: YfSpace.s,
          runSpacing: YfSpace.s,
          children: [
            for (var i = 0; i < pages.length; i++)
              YfPress(
                onTap: () => setState(() {
                  _pageIdx = i;
                  _selectedBtnIdx = 0;
                }),
                radius: YfRadii.chip,
                color: i == safePage ? p.accent : p.surface,
                selected: i == safePage,
                child: Padding(
                  padding: const EdgeInsets.symmetric(horizontal: YfSpace.l, vertical: YfSpace.s),
                  child: Text(
                    pages[i].name,
                    style: YfType.strong.copyWith(color: i == safePage ? p.onAccent : p.ink),
                  ),
                ),
              ),
            InlineButton(
              label: 'New page',
              onPage: true,
              onTap: () {
                final nextPage = DeckPage(
                  id: 'page_${pages.length + 1}',
                  name: 'Page ${pages.length + 1}',
                );
                core.run(SaveDeck(deck.copyWith(rev: deck.rev + 1, pages: [...pages, nextPage])));
              },
            ),
          ],
        ),
        // Dark deck board matching PCDeck.png
        Container(
          padding: const EdgeInsets.all(YfSpace.l),
          decoration: BoxDecoration(
            color: YfSwatch.night.color,
            borderRadius: BorderRadius.circular(YfRadii.picture),
          ),
          child: Column(
            spacing: YfSpace.s,
            children: [
              for (var r = 0; r < ((buttons.length + 1) / 4).ceil(); r++)
                IntrinsicHeight(
                  child: Row(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    spacing: YfSpace.s,
                    children: [
                      for (var c = 0; c < 4; c++)
                        Expanded(
                          child: Builder(
                            builder: (context) {
                              final idx = r * 4 + c;
                              if (idx == buttons.length) {
                                return YfPress(
                                  onTap: () {
                                    if (page == null) return;
                                    final added = DeckButton(
                                      id: 'btn_${DateTime.now().millisecondsSinceEpoch}',
                                      label: 'New',
                                      icon: 'sparkle',
                                      color: 'night',
                                    );
                                    final nextPages = [
                                      for (var i = 0; i < pages.length; i++)
                                        i == safePage
                                            ? page.copyWith(buttons: [...page.buttons, added])
                                            : pages[i],
                                    ];
                                    core.run(
                                      SaveDeck(deck.copyWith(rev: deck.rev + 1, pages: nextPages)),
                                    );
                                  },
                                  radius: YfRadii.card,
                                  color: YfBrand.yfph.dark.surface,
                                  label: 'Add deck button',
                                  child: ConstrainedBox(
                                    constraints: const BoxConstraints(minHeight: 84),
                                    child: Padding(
                                      padding: const EdgeInsets.all(YfSpace.m),
                                      child: Column(
                                        crossAxisAlignment: CrossAxisAlignment.start,
                                        mainAxisAlignment: MainAxisAlignment.spaceBetween,
                                        children: [
                                          Icon(Ph.plus, size: 20, color: YfBrand.yfph.dark.ink),
                                          Text(
                                            'Add',
                                            style: YfType.caption.copyWith(
                                              color: YfBrand.yfph.dark.ink,
                                            ),
                                          ),
                                        ],
                                      ),
                                    ),
                                  ),
                                );
                              }
                              if (idx > buttons.length) return const SizedBox.shrink();
                              final btn = buttons[idx];
                              final sw = _swatch(btn.color);
                              final bg = sw?.color ?? YfBrand.yfph.dark.surface;
                              final fg = sw?.on ?? YfBrand.yfph.dark.ink;
                              final isSel = idx == safeBtn;
                              return DragTarget<Object>(
                                onAcceptWithDetails: (d) {
                                  if (d.data is int) {
                                    _swapOrFolder(core, deck, safePage, d.data as int, idx);
                                  } else if (d.data is String) {
                                    _addStepToButton(core, deck, safePage, idx, d.data as String);
                                  }
                                },
                                builder: (context, candidates, _) => Draggable<Object>(
                                  data: idx,
                                  feedback: Material(
                                    color: p.bg.withValues(alpha: 0),
                                    child: Container(
                                      width: 88,
                                      height: 88,
                                      decoration: BoxDecoration(
                                        color: bg,
                                        borderRadius: BorderRadius.circular(YfRadii.card),
                                      ),
                                      alignment: Alignment.center,
                                      child: Text(
                                        btn.label,
                                        style: YfType.caption.copyWith(color: fg),
                                      ),
                                    ),
                                  ),
                                  child: Focus(
                                    onKeyEvent: (_, ev) {
                                      if (ev is KeyDownEvent &&
                                          ev.logicalKey == LogicalKeyboardKey.arrowRight) {
                                        _swapOrFolder(
                                          core,
                                          deck,
                                          safePage,
                                          idx,
                                          (idx + 1).clamp(0, buttons.length - 1),
                                        );
                                        return KeyEventResult.handled;
                                      }
                                      return KeyEventResult.ignored;
                                    },
                                    child: YfPress(
                                      onTap: () => setState(() => _selectedBtnIdx = idx),
                                      radius: YfRadii.card,
                                      color: bg,
                                      selected: isSel,
                                      label: btn.label,
                                      child: Container(
                                        constraints: const BoxConstraints(minHeight: 84),
                                        padding: const EdgeInsets.all(YfSpace.m),
                                        decoration: BoxDecoration(
                                          borderRadius: BorderRadius.circular(YfRadii.card),
                                          border: isSel || candidates.isNotEmpty
                                              ? Border.all(color: p.onAccent, width: 2)
                                              : null,
                                        ),
                                        child: Column(
                                          crossAxisAlignment: CrossAxisAlignment.start,
                                          mainAxisAlignment: MainAxisAlignment.spaceBetween,
                                          children: [
                                            Icon(iconByName(btn.icon), size: 20, color: fg),
                                            Text(
                                              btn.label,
                                              maxLines: 2,
                                              overflow: TextOverflow.ellipsis,
                                              style: YfType.caption.copyWith(
                                                color: fg,
                                                fontWeight: FontWeight.w600,
                                              ),
                                            ),
                                          ],
                                        ),
                                      ),
                                    ),
                                  ),
                                ),
                              );
                            },
                          ),
                        ),
                    ],
                  ),
                ),
            ],
          ),
        ),
        Text(
          'Drag to move. Drop one on another to make a folder.',
          style: YfType.caption.copyWith(color: p.inkSoft),
        ),
      ],
    );

    final inspector = Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.cards,
      children: [
        YfCard(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            spacing: YfSpace.m,
            children: [
              Text(selected?.label ?? 'Button', style: YfType.title.copyWith(color: p.ink)),
              if (selected != null && selected.tap.isNotEmpty)
                for (var i = 0; i < selected.tap.length; i++)
                  YfRow(icon: Ph.lightning, title: '${i + 1} ${_stepLabel(selected.tap[i])}')
              else
                Text('No steps yet.', style: YfType.caption.copyWith(color: p.inkSoft)),
              YfQuietButton(
                label: 'Add a step',
                icon: Ph.plus,
                onTap: selected == null
                    ? null
                    : () => _addStepToButton(core, deck, safePage, safeBtn, 'keys'),
              ),
            ],
          ),
        ),
        YfCard(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            spacing: YfSpace.m,
            children: [
              Text('Drag onto a button', style: YfType.strong.copyWith(color: p.ink)),
              Wrap(
                spacing: YfSpace.s,
                runSpacing: YfSpace.s,
                children: [
                  for (final act in _paletteActions)
                    Draggable<Object>(
                      data: act.$1,
                      feedback: Material(
                        color: p.bg.withValues(alpha: 0),
                        child: YfPill(act.$2, accent: true),
                      ),
                      child: YfPress(
                        onTap: selected == null
                            ? null
                            : () => _addStepToButton(core, deck, safePage, safeBtn, act.$1),
                        radius: YfRadii.chip,
                        color: p.raised,
                        label: 'Add ${act.$2} step',
                        child: Padding(
                          padding: const EdgeInsets.symmetric(
                            horizontal: YfSpace.m,
                            vertical: YfSpace.s,
                          ),
                          child: Row(
                            mainAxisSize: MainAxisSize.min,
                            spacing: YfSpace.xs,
                            children: [
                              Icon(act.$3, size: 14, color: p.accentText),
                              Text(act.$2, style: YfType.caption.copyWith(color: p.ink)),
                            ],
                          ),
                        ),
                      ),
                    ),
                ],
              ),
            ],
          ),
        ),
        YfCard(
          child: YfSwitchRow(
            icon: Ph.arrowsLeftRight,
            title: 'Show this page when OBS opens',
            value: _showOnObs,
            onChanged: (v) {
              setState(() => _showOnObs = v);
              core.run(SaveSettings({'deck_obs_auto': v}));
            },
          ),
        ),
      ],
    );

    return YfPage(
      title: 'Deck',
      back: false,
      maxWidth: 1120,
      actions: [
        InlineButton(
          label: 'Import',
          icon: Ph.downloadSimple,
          onPage: true,
          onTap: () => core.run(SaveSettings({'deck_import_requested': true})),
        ),
        InlineButton(
          label: 'Share page',
          icon: Ph.shareNetwork,
          onPage: true,
          onTap: () => core.run(SaveSettings({'deck_share_requested': true})),
        ),
      ],
      children: [
        LayoutBuilder(
          builder: (context, c) {
            if (c.maxWidth < 760) {
              return Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                spacing: YfSpace.cards,
                children: [gridCard, inspector],
              );
            }
            return Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              spacing: YfSpace.l,
              children: [
                Expanded(flex: 6, child: gridCard),
                Expanded(flex: 4, child: inspector),
              ],
            );
          },
        ),
      ],
    );
  }

  String _stepLabel(DeckStep s) => switch (s.kind) {
    'app' => 'Open ${s.args['name'] ?? 'OBS'}',
    'wait' => 'Wait ${((s.args['ms'] as num?)?.toInt() ?? 3000) ~/ 1000} seconds',
    'obs' => 'Start streaming',
    _ => s.kind,
  };

  YfSwatch? _swatch(String name) => switch (name) {
    'brick' => YfSwatch.brick,
    'cobalt' => YfSwatch.cobalt,
    'pine' => YfSwatch.pine,
    'sun' => YfSwatch.sun,
    'mist' => YfSwatch.mist,
    _ => null,
  };
}
