import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/ui/parts.dart';

/// Programmable Stream-Deck style button grid (`Deck.png`, always dark).
class DeckScreen extends ConsumerStatefulWidget {
  const DeckScreen({super.key});

  @override
  ConsumerState<DeckScreen> createState() => _DeckScreenState();
}

class _DeckScreenState extends ConsumerState<DeckScreen> {
  int _pageIndex = 0;
  bool _editMode = false;
  bool _followApp = true;
  String? _openFolderId;

  @override
  Widget build(BuildContext context) {
    final core = ref.watch(coreProvider);
    final state = ref.watch(stateProvider).value ?? core.now;
    final deck = state.deck;
    final pages = deck.pages;
    final safeIdx = pages.isEmpty ? 0 : _pageIndex.clamp(0, pages.length - 1);
    final currentPage = pages.isEmpty ? null : pages[safeIdx];
    final openFolder = _openFolderId == null || currentPage == null
        ? null
        : currentPage.buttons.where((b) => b.id == _openFolderId).firstOrNull;
    final visibleButtons = openFolder?.folder ?? currentPage?.buttons ?? const <DeckButton>[];

    return Theme(
      data: yfTheme(YfBrand.yfph.dark),
      child: Builder(
        builder: (context) {
          final p = context.yf;
          return YfPage(
            title: openFolder != null ? openFolder.label : 'Deck',
            actions: [
              if (openFolder != null)
                YfIconButton(
                  icon: Ph.arrowLeft,
                  label: 'Close folder',
                  onTap: () => setState(() => _openFolderId = null),
                ),
              YfIconButton(
                icon: _editMode ? Ph.check : Ph.pencilSimple,
                label: _editMode ? 'Done editing' : 'Edit deck',
                filled: _editMode,
                onTap: () => setState(() => _editMode = !_editMode),
              ),
            ],
            children: [
              if (pages.isNotEmpty)
                YfChips<int>(
                  scroll: true,
                  choices: [for (var i = 0; i < pages.length; i++) YfChoice(i, pages[i].name)],
                  value: safeIdx,
                  onChanged: (i) => setState(() {
                    _pageIndex = i;
                    _openFolderId = null;
                  }),
                ),
              if (_editMode)
                Text(
                  'Tap a button to edit, or drag to reorder.',
                  style: YfType.caption.copyWith(color: p.inkSoft),
                ),
              if (pages.isEmpty)
                YfEmpty(
                  icon: Ph.squaresFour,
                  title: 'No deck pages yet',
                  detail: 'Add your first button to start a deck.',
                  action: YfPrimaryButton(
                    label: 'Add a button',
                    icon: Ph.plus,
                    onTap: () => context.push('/deck/new'),
                  ),
                )
              else ...[
                _DeckButtonsGrid(
                  buttons: visibleButtons,
                  editMode: _editMode,
                  onTapButton: (btn) {
                    if (_editMode) {
                      context.push('/deck/${btn.id}');
                      return;
                    }
                    if (btn.folder != null && btn.folder!.isNotEmpty) {
                      setState(() => _openFolderId = btn.id);
                      return;
                    }
                    core.run(RunButton(btn.id));
                  },
                  onLongPressButton: (btn) {
                    if (_editMode) {
                      _deleteWithUndo(context, core, deck, safeIdx, btn);
                    } else if (btn.hold.isNotEmpty) {
                      core.run(RunButton(btn.id, long: true));
                    } else {
                      context.push('/deck/${btn.id}');
                    }
                  },
                  onAddTap: () => context.push('/deck/new'),
                  onReorder: (from, to) {
                    if (currentPage == null || openFolder != null) return;
                    if (from == to || from >= currentPage.buttons.length) return;
                    final nextButtons = [...currentPage.buttons];
                    final moved = nextButtons.removeAt(from);
                    final target = to.clamp(0, nextButtons.length);
                    nextButtons.insert(target, moved);
                    final nextPages = [
                      for (var i = 0; i < pages.length; i++)
                        i == safeIdx ? currentPage.copyWith(buttons: nextButtons) : pages[i],
                    ];
                    core.run(SaveDeck(deck.copyWith(rev: deck.rev + 1, pages: nextPages)));
                  },
                ),
                // Page indicator dots
                if (pages.length > 1)
                  Row(
                    mainAxisAlignment: MainAxisAlignment.center,
                    spacing: YfSpace.xs,
                    children: [
                      for (var i = 0; i < pages.length; i++)
                        AnimatedContainer(
                          duration: const Duration(milliseconds: 160),
                          width: i == safeIdx ? 20 : 6,
                          height: 6,
                          decoration: BoxDecoration(
                            color: i == safeIdx ? p.accent : p.raised,
                            borderRadius: BorderRadius.circular(3),
                          ),
                        ),
                    ],
                  ),
              ],
              YfCard.rows([
                YfSwitchRow(
                  icon: Ph.arrowsLeftRight,
                  title: 'Follow the open app',
                  detail: 'Shows the right page by itself',
                  value: _followApp,
                  onChanged: (v) {
                    setState(() => _followApp = v);
                    core.run(ChangeRole(state.me.id, RoleId.deck, {'follow_app': v}));
                  },
                ),
                YfRow(
                  icon: Ph.gauge,
                  title: 'PC monitor',
                  detail: 'CPU 31%, GPU 58%, 62°',
                  onTap: () => context.push('/stats'),
                ),
                YfRow(
                  icon: Ph.television,
                  title: 'TV remote',
                  detail: 'Living room TV',
                  onTap: () => context.push('/tv'),
                ),
                YfRow(
                  icon: Ph.lightning,
                  title: 'Automations',
                  detail: '4 running',
                  onTap: () => context.push('/auto'),
                ),
              ]),
            ],
          );
        },
      ),
    );
  }

  Future<void> _deleteWithUndo(
    BuildContext context,
    CoreApi core,
    Deck deck,
    int pageIdx,
    DeckButton removed,
  ) async {
    final page = deck.pages[pageIdx];
    final nextButtons = [
      for (final b in page.buttons)
        if (b.id != removed.id) b,
    ];
    final nextPages = [
      for (var i = 0; i < deck.pages.length; i++)
        i == pageIdx ? page.copyWith(buttons: nextButtons) : deck.pages[i],
    ];
    final updated = deck.copyWith(rev: deck.rev + 1, pages: nextPages);
    await core.run(SaveDeck(updated));
    if (!context.mounted) return;
    ScaffoldMessenger.of(context).showSnackBar(
      SnackBar(
        content: Text('Removed "${removed.label}"'),
        action: SnackBarAction(
          label: 'Undo',
          onPressed: () {
            core.run(SaveDeck(deck.copyWith(rev: updated.rev + 1)));
          },
        ),
      ),
    );
  }
}

class _DeckButtonsGrid extends StatelessWidget {
  const _DeckButtonsGrid({
    required this.buttons,
    required this.editMode,
    required this.onTapButton,
    required this.onLongPressButton,
    required this.onAddTap,
    required this.onReorder,
  });

  final List<DeckButton> buttons;
  final bool editMode;
  final ValueChanged<DeckButton> onTapButton;
  final ValueChanged<DeckButton> onLongPressButton;
  final VoidCallback onAddTap;
  final void Function(int from, int to) onReorder;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final total = buttons.length + 1; // +1 for Add tile
    final rowCount = (total / 4).ceil();

    return Column(
      spacing: YfSpace.s,
      children: [
        for (var r = 0; r < rowCount; r++)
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
                          return _AddDeckTile(onTap: onAddTap);
                        }
                        if (idx > buttons.length) {
                          return const SizedBox.shrink();
                        }
                        final btn = buttons[idx];
                        final tile = _DeckButtonTile(
                          button: btn,
                          editMode: editMode,
                          onTap: () => onTapButton(btn),
                          onLongPress: () => onLongPressButton(btn),
                        );
                        if (!editMode) return tile;
                        return DragTarget<int>(
                          onAcceptWithDetails: (d) => onReorder(d.data, idx),
                          builder: (context, candidates, _) => LongPressDraggable<int>(
                            data: idx,
                            feedback: SizedBox(
                              width: 82,
                              height: 82,
                              child: Material(color: p.bg.withValues(alpha: 0), child: tile),
                            ),
                            child: Container(
                              decoration: candidates.isNotEmpty
                                  ? BoxDecoration(
                                      border: Border.all(color: p.accent, width: 2),
                                      borderRadius: BorderRadius.circular(YfRadii.card),
                                    )
                                  : null,
                              child: tile,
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
    );
  }
}

class _DeckButtonTile extends StatelessWidget {
  const _DeckButtonTile({
    required this.button,
    required this.editMode,
    required this.onTap,
    required this.onLongPress,
  });

  final DeckButton button;
  final bool editMode;
  final VoidCallback onTap;
  final VoidCallback onLongPress;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final swatch = _swatchFor(button.color);
    final bg = swatch?.color ?? p.surface;
    final fg = swatch?.on ?? p.ink;
    final badge = button.folder != null && button.folder!.isNotEmpty
        ? '${button.folder!.length}'
        : (button.slider ? '64%' : null);

    return YfPress(
      onTap: onTap,
      onLongPress: onLongPress,
      radius: YfRadii.card,
      color: bg,
      haptic: true,
      label: editMode ? 'Edit ${button.label}' : button.label,
      child: ConstrainedBox(
        constraints: const BoxConstraints(minHeight: 82),
        child: Padding(
          padding: const EdgeInsets.all(YfSpace.s),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            mainAxisAlignment: MainAxisAlignment.spaceBetween,
            spacing: YfSpace.s,
            children: [
              Row(
                mainAxisAlignment: MainAxisAlignment.spaceBetween,
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Icon(iconByName(button.icon), size: 20, color: fg),
                  if (badge != null)
                    Flexible(
                      child: Text(
                        badge,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: YfType.caption.copyWith(color: fg.withValues(alpha: 0.85)),
                      ),
                    ),
                ],
              ),
              Text(
                button.label,
                maxLines: 2,
                overflow: TextOverflow.ellipsis,
                style: YfType.caption.copyWith(color: fg, fontWeight: FontWeight.w600),
              ),
            ],
          ),
        ),
      ),
    );
  }

  YfSwatch? _swatchFor(String name) => switch (name) {
    'cobalt' => YfSwatch.cobalt,
    'brick' => YfSwatch.brick,
    'sun' => YfSwatch.sun,
    'pine' => YfSwatch.pine,
    'mist' => YfSwatch.mist,
    'night' => null,
    _ => null,
  };
}

class _AddDeckTile extends StatelessWidget {
  const _AddDeckTile({required this.onTap});

  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return YfPress(
      onTap: onTap,
      radius: YfRadii.card,
      color: p.surface,
      label: 'Add deck button',
      child: ConstrainedBox(
        constraints: const BoxConstraints(minHeight: 82),
        child: Padding(
          padding: const EdgeInsets.all(YfSpace.s),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            mainAxisAlignment: MainAxisAlignment.spaceBetween,
            spacing: YfSpace.s,
            children: [
              Icon(Ph.plus, size: 20, color: p.ink),
              Text('Add', style: YfType.caption.copyWith(color: p.ink)),
            ],
          ),
        ),
      ),
    );
  }
}
