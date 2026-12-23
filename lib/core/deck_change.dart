import 'package:yfph/core/models.dart';

/// Changes of a deck. Each gives back a new deck and leaves the old one alone.
extension DeckChange on Deck {
  Deck _with(List<DeckPage> pages) => copyWith(rev: rev + 1, pages: pages);

  /// The button with this id, also inside folders.
  DeckButton? button(String id) {
    for (final p in pages) {
      for (final b in p.buttons) {
        if (b.id == id) return b;
        for (final c in b.folder ?? const <DeckButton>[]) {
          if (c.id == id) return c;
        }
      }
    }
    return null;
  }

  /// The page that shows this button.
  DeckPage? pageOf(String id) => pages
      .where((p) => p.buttons.any((b) => b.id == id || (b.folder?.any((c) => c.id == id) ?? false)))
      .firstOrNull;

  /// The buttons of a page, or of the folder [folder] on it, changed by [f].
  Deck _list(String page, String? folder, List<DeckButton> Function(List<DeckButton>) f) => _with([
    for (final p in pages)
      if (p.id != page)
        p
      else if (folder == null)
        p.copyWith(buttons: f(p.buttons))
      else
        p.copyWith(
          buttons: [
            for (final b in p.buttons)
              b.id == folder ? b.copyWith(folder: f(b.folder ?? const [])) : b,
          ],
        ),
  ]);

  /// Puts [button] in the place of the one with its id, or at the end of the page or folder.
  Deck put(DeckButton button, {required String page, String? folder}) {
    if (this.button(button.id) == null) {
      return _list(page, folder, (all) => [...all, button]);
    }
    DeckButton swap(DeckButton b) => b.id == button.id
        ? button
        : b.folder == null
        ? b
        : b.copyWith(folder: [for (final c in b.folder!) swap(c)]);
    return _with([
      for (final p in pages) p.copyWith(buttons: [for (final b in p.buttons) swap(b)]),
    ]);
  }

  Deck remove(String id) => _with([
    for (final p in pages)
      p.copyWith(
        buttons: [
          for (final b in p.buttons)
            if (b.id != id)
              b.folder == null
                  ? b
                  : b.copyWith(
                      folder: [
                        for (final c in b.folder!)
                          if (c.id != id) c,
                      ],
                    ),
        ],
      ),
  ]);

  /// Moves a button before the place [to] of the same page or folder.
  Deck move(String id, int to, {required String page, String? folder}) =>
      _list(page, folder, (all) {
        final from = all.indexWhere((b) => b.id == id);
        if (from < 0) return all;
        final next = [...all];
        final b = next.removeAt(from);
        next.insert((to > from ? to - 1 : to).clamp(0, next.length), b);
        return next;
      });

  /// Drops a button on another one: both are in a folder afterwards.
  Deck into(String id, String target, {required String page}) {
    final moved = button(id);
    final on = button(target);
    if (id == target || moved == null || on == null || moved.folder != null) return this;
    final folder = on.folder != null
        ? on.copyWith(folder: [...on.folder!, moved])
        : DeckButton(
            id: 'folder_${on.id}',
            label: 'Folder',
            icon: 'folder',
            color: 'mist',
            folder: [on, moved],
          );
    return _list(page, null, (all) {
      return [
        for (final b in all)
          if (b.id != id) b.id == target ? folder : b,
      ];
    });
  }

  /// Takes a button out of its folder. An empty folder goes away.
  Deck out(String id) {
    final b = button(id);
    final p = pageOf(id);
    if (b == null || p == null) return this;
    return _list(p.id, null, (all) {
      return [
        for (final f in all)
          if (f.folder?.any((c) => c.id == id) ?? false) ...[
            if (f.folder!.length > 1)
              f.copyWith(
                folder: [
                  for (final c in f.folder!)
                    if (c.id != id) c,
                ],
              ),
            b,
          ] else
            f,
      ];
    });
  }

  Deck putPage(DeckPage page) => _with(
    pages.any((p) => p.id == page.id)
        ? [for (final p in pages) p.id == page.id ? page : p]
        : [...pages, page],
  );

  Deck removePage(String id) => _with([
    for (final p in pages)
      if (p.id != id) p,
  ]);

  Deck movePage(String id, int by) {
    final from = pages.indexWhere((p) => p.id == id);
    final to = from + by;
    if (from < 0 || to < 0 || to >= pages.length) return this;
    final next = [...pages];
    next.insert(to, next.removeAt(from));
    return _with(next);
  }

  /// The page that belongs to the app in front, if any.
  DeckPage? pageFor(ComputerInfo? pc) {
    final names = [
      pc?.frontApp,
      pc?.frontAppName,
    ].nonNulls.map((s) => s.toLowerCase()).where((s) => s.isNotEmpty);
    for (final p in pages) {
      final app = p.app?.toLowerCase() ?? '';
      if (app.isNotEmpty && names.any((n) => n.contains(app) || app.contains(n))) return p;
    }
    return null;
  }
}

/// New ids for a page from a file, so that nothing on the deck is replaced. Scripts of others are
/// off until they are allowed.
DeckPage pageFromFile(DeckPage p, int now) {
  var n = 0;
  DeckButton fresh(DeckButton b) => b.copyWith(
    id: 'b${now}_${n++}',
    scriptAllowed: false,
    folder: b.folder == null ? null : [for (final c in b.folder!) fresh(c)],
  );
  return DeckPage(
    id: 'p$now',
    name: p.name.isEmpty ? 'New page' : p.name,
    app: p.app,
    buttons: [for (final b in p.buttons) fresh(b)],
  );
}
