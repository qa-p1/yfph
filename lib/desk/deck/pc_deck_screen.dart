import 'dart:async';
import 'dart:convert';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/deck_change.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/desk/on_phone.dart';
import 'package:yfph/ui/deck_board.dart';
import 'package:yfph/ui/deck_look.dart';
import 'package:yfph/ui/parts.dart';
import 'package:yfph/ui/steps.dart';

/// A page of a deck as a file, and back. Null when it is something else.
@visibleForTesting
Uint8List pageToFile(DeckPage p) =>
    Uint8List.fromList(utf8.encode(jsonEncode({'yfph': 'deck page', 'page': p.toJson()})));

@visibleForTesting
DeckPage? pageOfFile(List<int> bytes, int now) {
  try {
    final v = jsonDecode(utf8.decode(bytes));
    if (v is! Map<String, Object?> || v['yfph'] != 'deck page') return null;
    return pageFromFile(DeckPage.fromJson(v['page']! as Map<String, Object?>), now);
  } catch (_) {
    return null;
  }
}

/// The deck of the phones, with what every button does (`PCDeck.png`).
class PcDeckScreen extends ConsumerStatefulWidget {
  const PcDeckScreen({super.key});

  @override
  ConsumerState<PcDeckScreen> createState() => _PcDeckScreenState();
}

class _PcDeckScreenState extends ConsumerState<PcDeckScreen> {
  String? _page;
  String? _folder;
  String? _button;
  bool _long = false;

  CoreApi get _core => ref.read(coreProvider);

  void _save(Deck d) => unawaited(tryIt(context, () => _core.run(SaveDeck(d))));

  void _go(String page) => setState(() {
    _page = page;
    _folder = _button = null;
  });

  Future<void> _newPage(Deck deck) async {
    final name = await askText(context, title: 'Name of the page', yes: 'Add it', max: 16);
    if (name == null || !mounted) return;
    final id = 'p${DateTime.now().millisecondsSinceEpoch}';
    _save(deck.putPage(DeckPage(id: id, name: name)));
    _go(id);
  }

  Future<void> _import(Deck deck) async {
    final f = await pickFile(kinds: const ['yfpage', 'json']);
    if (f == null || !mounted) return;
    final page = pageOfFile(f.bytes, DateTime.now().millisecondsSinceEpoch);
    if (page == null) return say(context, 'That is not a page of a yfph deck.');
    _save(deck.putPage(page));
    _go(page.id);
  }

  void _add(Deck deck, DeckPage page, String? folder) {
    final b = DeckButton(
      id: 'b${DateTime.now().millisecondsSinceEpoch}',
      label: 'New button',
      icon: 'sparkle',
      color: 'cobalt',
    );
    _save(deck.put(b, page: page.id, folder: folder));
    setState(() => _button = b.id);
  }

  Future<void> _dropped(Deck deck, DeckPage page, DeckButton b, String kind) async {
    setState(() => _button = b.id);
    if (b.folder != null) return say(context, 'Drop it on a button in the folder.');
    final step = await editStep(context, ref, DeckStep(kind: kind));
    if (step == null || !mounted) return;
    final now = _core.now.deck;
    final fresh = now.button(b.id) ?? b;
    _save(now.put(fresh.copyWith(tap: [...fresh.tap, step]), page: page.id));
  }

  Future<void> _delete(Deck deck, DeckButton b) async {
    final yes = await ask(
      context,
      title: 'Delete ${b.label}?',
      detail: b.folder == null
          ? 'The button goes away from the deck.'
          : 'The ${b.folder!.length} buttons in it go too.',
      yes: 'Delete',
      danger: true,
    );
    if (yes && mounted) _save(_core.now.deck.remove(b.id));
  }

  /// Arrow keys choose a button. With Alt they move it.
  KeyEventResult _key(KeyEvent e, Deck deck, DeckPage page, List<DeckButton> all) {
    if (e is KeyUpEvent || all.isEmpty) return KeyEventResult.ignored;
    final by = switch (e.logicalKey) {
      LogicalKeyboardKey.arrowLeft => -1,
      LogicalKeyboardKey.arrowRight => 1,
      LogicalKeyboardKey.arrowUp => -4,
      LogicalKeyboardKey.arrowDown => 4,
      _ => 0,
    };
    final at = all.indexWhere((b) => b.id == _button);
    if (e.logicalKey == LogicalKeyboardKey.delete && at >= 0) {
      unawaited(_delete(deck, all[at]));
      return KeyEventResult.handled;
    }
    if (by == 0) return KeyEventResult.ignored;
    final to = at < 0 ? 0 : at + by;
    if (to < 0 || to >= all.length) return KeyEventResult.handled;
    if (HardwareKeyboard.instance.isAltPressed && at >= 0) {
      _save(deck.move(all[at].id, by > 0 ? to + 1 : to, page: page.id, folder: _folder));
    } else {
      setState(() => _button = all[to].id);
    }
    return KeyEventResult.handled;
  }

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final deck = ref.live.deck;
    final page = deck.pages.where((x) => x.id == _page).firstOrNull ?? deck.pages.firstOrNull;
    final folder = page?.buttons.where((b) => b.id == _folder && b.folder != null).firstOrNull;
    final all = folder?.folder ?? page?.buttons ?? const <DeckButton>[];
    final button = all.where((b) => b.id == _button).firstOrNull ?? folder ?? all.firstOrNull;
    final now = ref.watch(topicProvider('deck'));
    final narrow = MediaQuery.sizeOf(context).width < 640;
    final files = [
      InlineButton(
        label: 'Import',
        icon: Ph.downloadSimple,
        onPage: true,
        onTap: () => unawaited(_import(deck)),
      ),
      if (page != null)
        InlineButton(
          label: 'Share page',
          icon: Ph.shareNetwork,
          onPage: true,
          onTap: () => unawaited(saveBytes(context, '${page.name}.yfpage', pageToFile(page))),
        ),
    ];

    final left = <Widget>[
      YfChips<String>(
        choices: [
          for (final x in deck.pages) YfChoice(x.id, x.name),
          const YfChoice('+', 'New page'),
        ],
        value: page?.id ?? '',
        onChanged: (id) => id == '+' ? unawaited(_newPage(deck)) : _go(id),
      ),
      if (page == null)
        const YfEmpty(
          icon: Ph.squaresFour,
          title: 'No pages yet',
          detail: 'Make a page, and it is on your phones at once.',
        )
      else ...[
        Focus(
          onKeyEvent: (_, e) => _key(e, deck, page, all),
          child: Container(
            padding: const EdgeInsets.all(YfSpace.l),
            decoration: BoxDecoration(
              color: YfBrand.yfph.dark.bg,
              borderRadius: BorderRadius.circular(YfRadii.picture),
            ),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              spacing: YfSpace.m,
              children: [
                if (folder != null)
                  Theme(
                    data: yfTheme(YfBrand.yfph.dark),
                    child: YfQuietButton(
                      label: 'Back to ${page.name}',
                      icon: Ph.arrowLeft,
                      onPage: true,
                      onTap: () => setState(() => _folder = null),
                    ),
                  ),
                DeckBoard(
                  buttons: all,
                  height: 104,
                  gap: 10,
                  selected: button?.id,
                  quickDrag: true,
                  on: {for (final id in now?['on'] as List<Object?>? ?? const <Object?>[]) '$id'},
                  corner: {
                    for (final e in (now?['corner'] as Map<Object?, Object?>? ?? const {}).entries)
                      '${e.key}': '${e.value}',
                  },
                  onTap: (b) => setState(() {
                    // A folder opens with a second click.
                    if (b.folder != null && _button == b.id) _folder = b.id;
                    _button = b.id;
                  }),
                  onAdd: () => _add(deck, page, folder?.id),
                  onDrop: (b, kind) => unawaited(_dropped(deck, page, b, kind)),
                  moving: DeckMoves(
                    to: (id, to) => _save(deck.move(id, to, page: page.id, folder: folder?.id)),
                    into: folder != null
                        ? null
                        : (id, on) => _save(deck.into(id, on, page: page.id)),
                  ),
                ),
              ],
            ),
          ),
        ),
        Text(
          'Drag to move. Drop one on another to make a folder. Click a folder again to open it.',
          style: YfType.caption.copyWith(color: p.inkSoft),
        ),
      ],
    ];

    final right = <Widget>[
      if (page != null && button != null) ..._inspector(context, deck, page, button, folder),
      if (page != null)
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
                  for (final (kind, title, icon) in stepKinds)
                    Draggable<Object>(
                      data: kind,
                      feedback: Material(
                        type: MaterialType.transparency,
                        child: YfPill(title, icon: icon, accent: true),
                      ),
                      child: MouseRegion(
                        cursor: SystemMouseCursors.grab,
                        child: YfPill(title, icon: icon),
                      ),
                    ),
                ],
              ),
            ],
          ),
        ),
      if (page != null) _pageCard(context, deck, page),
    ];

    return YfPage(
      title: 'Deck',
      back: false,
      maxWidth: 1120,
      actions: narrow ? const [] : files,
      children: [
        if (narrow) Wrap(spacing: YfSpace.s, runSpacing: YfSpace.s, children: files),
        TwoPanes(left: left, right: right),
      ],
    );
  }

  List<Widget> _inspector(
    BuildContext context,
    Deck deck,
    DeckPage page,
    DeckButton b,
    DeckButton? folder,
  ) {
    final p = context.yf;
    void put(DeckButton next) => _save(_core.now.deck.put(next, page: page.id));
    final steps = _long ? b.hold : b.tap;
    return [
      YfCard(
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          spacing: YfSpace.m,
          children: [
            Text(b.label, style: YfType.heading.copyWith(color: p.ink)),
            if (b.folder != null)
              Text(
                b.folder!.length == 1
                    ? 'A folder with 1 button'
                    : 'A folder with ${b.folder!.length} buttons',
                style: YfType.body.copyWith(color: p.inkSoft),
              )
            else ...[
              YfSegmented<bool>(
                values: const [false, true],
                labels: const ['Tap', 'Long press'],
                value: _long,
                onChanged: (v) => setState(() => _long = v),
              ),
              StepList(
                key: ValueKey('${b.id} $_long'),
                steps: steps,
                onChanged: (l) => put(_long ? b.copyWith(hold: l) : b.copyWith(tap: l)),
              ),
              if (b.hasScript)
                YfSwitchRow(
                  icon: Ph.shieldCheck,
                  title: 'Allow its script',
                  detail: 'It can do anything on this computer',
                  value: b.scriptAllowed,
                  onChanged: (v) => put(b.copyWith(scriptAllowed: v)),
                ),
              if (b.tap.isNotEmpty)
                YfQuietButton(
                  label: 'Try it',
                  icon: Ph.play,
                  onTap: () => unawaited(
                    tryIt(
                      context,
                      () => _core.ask(
                        'deck.do',
                        {'id': b.id, 'long': _long},
                        '',
                        const Duration(minutes: 5),
                      ),
                    ),
                  ),
                ),
            ],
          ],
        ),
      ),
      FaceCard(face: b.face, onChanged: (f) => put(b.withFace(f))),
      if (b.alt case final alt?)
        FaceCard(
          title: 'While it is on',
          face: alt,
          onChanged: (f) => put(b.copyWith(alt: f)),
        ),
      YfCard.rows([
        if (b.folder == null && (b.alt != null || knowsItsState(b)))
          YfSwitchRow(
            icon: Ph.toggleLeft,
            title: 'Look different while it is on',
            value: b.alt != null,
            onChanged: (v) => put(
              v
                  ? b.copyWith(
                      alt: DeckFace(
                        label: b.label,
                        icon: b.icon,
                        color: b.color == 'brick' ? 'cobalt' : 'brick',
                      ),
                    )
                  : b.copyWith(clearAlt: true),
            ),
          ),
        if (b.tap.any((s) => s.kind == 'volume'))
          YfSwitchRow(
            icon: Ph.arrowsDownUp,
            title: 'Slide on it for the volume',
            value: b.slider,
            onChanged: (v) => put(b.copyWith(slider: v)),
          ),
        if (folder != null && b.id != folder.id)
          YfQuietButton(
            label: 'Take it out of the folder',
            icon: Ph.folderMinus,
            onTap: () => _save(_core.now.deck.out(b.id)),
          ),
        YfQuietButton(
          label: b.folder == null ? 'Delete this button' : 'Delete this folder',
          icon: Ph.trash,
          danger: true,
          onTap: () => unawaited(_delete(deck, b)),
        ),
      ]),
    ];
  }

  Widget _pageCard(BuildContext context, Deck deck, DeckPage page) {
    final app = page.app ?? '';
    return YfCard.rows([
      YfRow(
        icon: Ph.arrowsLeftRight,
        title: app.isEmpty ? 'Show this page with an app' : 'Shown when $app opens',
        detail: 'Phones that follow the open app switch to it',
        trailing: InlineButton(
          label: app.isEmpty ? 'Choose' : 'Forget',
          onTap: () async {
            if (app.isNotEmpty) return _save(deck.putPage(page.copyWith(clearApp: true)));
            final got = await editStep(context, ref, const DeckStep(kind: 'app'));
            if (got != null) {
              _save(_core.now.deck.putPage(page.copyWith(app: got.args.str('name'))));
            }
          },
        ),
      ),
      PairRow([
        YfQuietButton(
          label: 'Rename page',
          icon: Ph.pencilSimple,
          onTap: () async {
            final name = await askText(
              context,
              title: 'Name of the page',
              yes: 'Save',
              start: page.name,
              max: 16,
            );
            if (name != null) _save(_core.now.deck.putPage(page.copyWith(name: name)));
          },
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
            if (yes) _save(_core.now.deck.removePage(page.id));
          },
        ),
      ]),
    ]);
  }
}
