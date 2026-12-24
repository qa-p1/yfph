import 'dart:async';

import 'package:flutter/services.dart' show HapticFeedback;
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/deck_change.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/ui/deck_board.dart';
import 'package:yfph/ui/parts.dart';
import 'package:yfph/ui/steps.dart';

/// Buttons that do anything on the computer (`Deck.png`, always dark).
class DeckScreen extends ConsumerStatefulWidget {
  const DeckScreen({super.key});

  @override
  ConsumerState<DeckScreen> createState() => _DeckScreenState();
}

class _DeckScreenState extends ConsumerState<DeckScreen> {
  String? _page;
  String? _folder;
  bool _editing = false;

  /// Buttons whose steps run right now.
  final _running = <String>{};
  double? _volume;
  Timer? _settled;
  DateTime _told = DateTime(0);

  CoreApi get _core => ref.read(coreProvider);

  @override
  void initState() {
    super.initState();
    final s = _core.now;
    // A preset can say which page it wants.
    final wanted = s.roles[s.me.id]?[RoleId.deck]?.settings['page'];
    _page = _follow(s)?.id ?? (wanted is String ? wanted : ref.keptNow('deck.page', ''));
  }

  @override
  void dispose() {
    _settled?.cancel();
    super.dispose();
  }

  DeckPage? _follow(CoreState s) =>
      ref.keptNow('deck.follow', true) ? s.deck.pageFor(s.computer) : null;

  void _go(String page) {
    setState(() {
      _page = page;
      _folder = null;
    });
    ref.keep('deck.page', page);
  }

  Future<void> _run(DeckButton b, {bool long = false}) async {
    if (b.folder != null) return setState(() => _folder = b.id);
    if (b.tap.isEmpty && b.hold.isEmpty) {
      return say(context, 'This button does nothing yet. Tap the pencil to change it.');
    }
    // The same button again stops steps that still run.
    setState(() => _running.add(b.id));
    await tryIt(
      context,
      () => _core.ask('deck.do', {'id': b.id, 'long': long}, '', const Duration(minutes: 5)),
    );
    if (mounted) setState(() => _running.remove(b.id));
  }

  void _slide(DeckButton b, double by) {
    final v = ((_volume ?? _core.now.computer?.volume ?? .5) + by).clamp(0, 1).toDouble();
    setState(() => _volume = v);
    _settled?.cancel();
    _settled = Timer(const Duration(milliseconds: 900), () {
      _core.hint('mixer.all', {'volume': v});
      if (mounted) setState(() => _volume = null);
    });
    final now = DateTime.now();
    if (now.difference(_told).inMilliseconds < 50) return;
    _told = now;
    _core.hint('mixer.all', {'volume': v});
  }

  void _save(Deck deck) => unawaited(tryIt(context, () => _core.run(SaveDeck(deck))));

  Future<void> _newPage(Deck deck) async {
    final name = await askText(context, title: 'Name of the page', yes: 'Add it', max: 16);
    if (name == null || !mounted) return;
    final id = 'p${DateTime.now().millisecondsSinceEpoch}';
    _save(deck.putPage(DeckPage(id: id, name: name)));
    _go(id);
  }

  @override
  Widget build(BuildContext context) {
    // Another app is in front on the computer.
    ref.listen(stateProvider, (before, next) {
      final (a, b) = (before?.value?.computer?.frontApp, next.value);
      if (b == null || a == b.computer?.frontApp || _editing) return;
      final page = _follow(b);
      if (page != null && page.id != _page) _go(page.id);
    });
    final s = ref.live;
    final deck = s.deck;
    final page = deck.pages.where((p) => p.id == _page).firstOrNull ?? deck.pages.firstOrNull;
    final folder = page?.buttons.where((b) => b.id == _folder && b.folder != null).firstOrNull;
    final buttons = folder?.folder ?? page?.buttons ?? const <DeckButton>[];
    final pc = ref.watch(reachableProvider) != null;
    final now = ref.watch(topicProvider('deck'));
    final corner = {
      for (final e in (now?['corner'] as Map<Object?, Object?>? ?? const {}).entries)
        '${e.key}': '${e.value}',
      for (final id in _running) id: '…',
      if (_volume != null)
        for (final b in buttons)
          if (b.slider) b.id: '${(_volume! * 100).round()}%',
    };

    return DarkPage(
      builder: (context) {
        final p = context.yf;
        return YfPage(
          title: folder?.label ?? 'Deck',
          actions: [
            if (page != null)
              YfIconButton(
                icon: _editing ? Ph.check : Ph.pencilSimple,
                label: _editing ? 'Done' : 'Change the deck',
                filled: _editing,
                onTap: () => setState(() => _editing = !_editing),
              ),
          ],
          children: [
            if (page != null)
              YfChips<String>(
                scroll: true,
                choices: [
                  for (final x in deck.pages) YfChoice(x.id, x.name),
                  if (_editing) const YfChoice('+', 'New page', icon: Ph.plus),
                ],
                value: page.id,
                onChanged: (id) => id == '+' ? unawaited(_newPage(deck)) : _go(id),
              ),
            if (!pc)
              Text(
                'Your computer is not connected, so the buttons wait.',
                style: YfType.body.copyWith(color: p.inkSoft),
              )
            else if (_editing)
              Text(
                'Tap a button to change it. Press and drag to move it, or drop it on another one '
                'for a folder.',
                style: YfType.caption.copyWith(color: p.inkSoft),
              ),
            if (folder != null)
              YfQuietButton(
                label: 'Back to ${page!.name}',
                icon: Ph.arrowLeft,
                onPage: true,
                onTap: () => setState(() => _folder = null),
              ),
            if (page == null)
              YfEmpty(
                icon: Ph.squaresFour,
                title: 'No deck yet',
                detail: pc
                    ? 'Buttons that open apps, press keys, play sounds and more.'
                    : 'Connect your computer. The deck is kept there.',
                action: pc
                    ? YfPrimaryButton(
                        label: 'Make a page',
                        icon: Ph.plus,
                        onTap: () => unawaited(_newPage(deck)),
                      )
                    : null,
              )
            else
              GestureDetector(
                onHorizontalDragEnd: folder != null || _editing
                    ? null
                    : (d) {
                        final v = d.primaryVelocity ?? 0;
                        if (v.abs() < 200) return;
                        final to = deck.pages.indexOf(page) + (v < 0 ? 1 : -1);
                        if (to >= 0 && to < deck.pages.length) _go(deck.pages[to].id);
                      },
                child: DeckBoard(
                  buttons: buttons,
                  columns: MediaQuery.orientationOf(context) == Orientation.landscape ? 6 : 4,
                  height: 101,
                  on: {for (final id in now?['on'] as List<Object?>? ?? const <Object?>[]) '$id'},
                  corner: corner,
                  onTap: (b) {
                    if (!_editing) {
                      unawaited(_run(b));
                    } else if (b.folder != null) {
                      setState(() => _folder = b.id);
                    } else {
                      unawaited(context.push('/deck/${b.id}'));
                    }
                  },
                  onLongPress: (b) {
                    HapticFeedback.mediumImpact().ignore();
                    b.hold.isEmpty
                        ? unawaited(context.push('/deck/${b.id}'))
                        : unawaited(_run(b, long: true));
                  },
                  onSlide: _slide,
                  onAdd: () => unawaited(
                    context.push('/deck/new?page=${page.id}&folder=${folder?.id ?? ''}'),
                  ),
                  moving: !_editing
                      ? null
                      : DeckMoves(
                          to: (id, to) =>
                              _save(deck.move(id, to, page: page.id, folder: folder?.id)),
                          into: folder != null
                              ? null
                              : (id, on) => _save(deck.into(id, on, page: page.id)),
                        ),
                ),
              ),
            if (folder != null && _editing)
              YfQuietButton(
                label: 'Name and look of this folder',
                icon: Ph.folder,
                onPage: true,
                onTap: () => unawaited(context.push('/deck/${folder.id}')),
              ),
            if (_editing && page != null && folder == null) _PageCard(deck: deck, page: page),
            if (deck.pages.length > 1 && !_editing && folder == null)
              ExcludeSemantics(
                child: Row(
                  mainAxisAlignment: MainAxisAlignment.center,
                  spacing: 6,
                  children: [
                    for (final x in deck.pages)
                      Container(
                        width: x.id == page?.id ? 20 : 6,
                        height: 6,
                        decoration: BoxDecoration(
                          color: x.id == page?.id ? p.accent : p.raised,
                          borderRadius: BorderRadius.circular(YfRadii.pill),
                        ),
                      ),
                  ],
                ),
              ),
            if (!_editing) const _Rows(),
          ],
        );
      },
    );
  }
}

/// Name, app and place of a page.
class _PageCard extends ConsumerWidget {
  const _PageCard({required this.deck, required this.page});

  final Deck deck;
  final DeckPage page;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    void save(Deck d) => unawaited(tryIt(context, () => ref.read(coreProvider).run(SaveDeck(d))));
    return YfCard.rows([
      YfRow(
        icon: Ph.textAa,
        title: page.name,
        detail: 'Name of this page',
        trailing: InlineButton(
          label: 'Change',
          onTap: () async {
            final name = await askText(
              context,
              title: 'Name of the page',
              yes: 'Save',
              start: page.name,
              max: 16,
            );
            if (name != null) save(deck.putPage(page.copyWith(name: name)));
          },
        ),
      ),
      YfRow(
        icon: Ph.appWindow,
        title: (page.app ?? '').isEmpty ? 'Not for one app' : 'Shown with ${page.app}',
        detail: 'This page comes up when the app is in front',
        trailing: InlineButton(
          label: (page.app ?? '').isEmpty ? 'Choose' : 'Forget',
          onTap: () async {
            if ((page.app ?? '').isNotEmpty) {
              return save(deck.putPage(page.copyWith(clearApp: true)));
            }
            final app = await editStep(context, ref, const DeckStep(kind: 'app'));
            if (app != null) save(deck.putPage(page.copyWith(app: app.args.str('name'))));
          },
        ),
      ),
      PairRow([
        YfQuietButton(
          label: 'Move left',
          icon: Ph.arrowLeft,
          onTap: deck.pages.first.id == page.id ? null : () => save(deck.movePage(page.id, -1)),
        ),
        YfQuietButton(
          label: 'Delete page',
          icon: Ph.trash,
          danger: true,
          onTap: () async {
            final yes =
                page.buttons.isEmpty ||
                await ask(
                  context,
                  title: 'Delete ${page.name}?',
                  detail: 'Its ${page.buttons.length} buttons go too.',
                  yes: 'Delete',
                  danger: true,
                );
            if (yes) save(deck.removePage(page.id));
          },
        ),
      ]),
    ]);
  }
}

/// What the computer does, the TV and the rules, one tap away.
class _Rows extends ConsumerWidget {
  const _Rows();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final stats = ref.watch(topicProvider('stats'));
    final auto = ref.watch(topicProvider('auto'));
    final tv = ref.kept<Map<String, Object?>>('tv.last', const {}).str('name');
    final parts = [
      if (stats?['cpu'] case final num v) 'CPU ${v.round()}%',
      if (stats?['gpu'] case final num v) 'GPU ${v.round()}%',
      if (stats?['temp'] case final num v) '${v.round()}°',
    ];
    final rules = auto?.maps('rules').where((r) => r.yes('on')).length;
    return YfCard.rows([
      YfSwitchRow(
        icon: Ph.arrowsLeftRight,
        title: 'Follow the open app',
        detail: 'Shows the right page by itself',
        value: ref.kept('deck.follow', true),
        onChanged: (v) => ref.keep('deck.follow', v),
      ),
      YfRow(
        icon: Ph.gauge,
        title: 'PC monitor',
        detail: parts.isEmpty ? 'How busy and how warm it is' : parts.join(', '),
        onTap: () => context.push('/stats'),
      ),
      YfRow(
        icon: Ph.television,
        title: 'TV remote',
        detail: tv.isEmpty ? 'For the TV in your home' : tv,
        onTap: () => context.push('/tv'),
      ),
      YfRow(
        icon: Ph.lightning,
        title: 'Automations',
        detail: rules == null
            ? 'When this happens, do that'
            : rules == 0
            ? 'None on yet'
            : '$rules running',
        onTap: () => context.push('/auto'),
      ),
    ]);
  }
}
