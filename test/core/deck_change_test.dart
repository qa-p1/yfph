import 'package:flutter_test/flutter_test.dart';
import 'package:yfph/core/deck_change.dart';
import 'package:yfph/core/models.dart';

DeckButton _b(String id, {List<DeckButton>? folder}) =>
    DeckButton(id: id, label: id, icon: 'star', color: 'night', folder: folder);

List<String> _ids(Deck d, [String? folder]) => [
  for (final b
      in folder == null ? d.pages.first.buttons : d.button(folder)?.folder ?? const <DeckButton>[])
    b.id,
];

void main() {
  final deck = Deck(
    rev: 3,
    pages: [
      DeckPage(id: 'p', name: 'P', app: 'OBS Studio', buttons: [_b('a'), _b('b'), _b('c')]),
      const DeckPage(id: 'q', name: 'Q', app: 'zoom'),
    ],
  );

  test('moving puts a button between two others', () {
    expect(_ids(deck.move('a', 3, page: 'p')), ['b', 'c', 'a']);
    expect(_ids(deck.move('a', 2, page: 'p')), ['b', 'a', 'c']);
    expect(_ids(deck.move('c', 0, page: 'p')), ['c', 'a', 'b']);
    expect(deck.move('c', 0, page: 'p').rev, 4);
  });

  test('one on another makes a folder, and out of it again', () {
    var d = deck.into('a', 'b', page: 'p');
    expect(_ids(d), ['folder_b', 'c']);
    expect(_ids(d, 'folder_b'), ['b', 'a']);
    d = d.into('c', 'folder_b', page: 'p');
    expect(_ids(d, 'folder_b'), ['b', 'a', 'c']);
    expect(d.pageOf('c')!.id, 'p');
    d = d.put(_b('c').copyWith(label: 'New'), page: 'p');
    expect(d.button('c')!.label, 'New');
    d = d.out('b').out('a');
    expect(_ids(d), ['folder_b', 'a', 'b']);
    d = d.out('c');
    expect(_ids(d), ['c', 'a', 'b'], reason: 'an empty folder goes away');
    // A folder does not go into another one.
    final two = deck.into('a', 'b', page: 'p');
    expect(_ids(two.into('folder_b', 'c', page: 'p')), _ids(two));
  });

  test('the page of the open app is found', () {
    DeckPage? page(String? id, String? name) =>
        deck.pageFor(ComputerInfo(frontApp: id, frontAppName: name));
    expect(page('obs64', 'OBS Studio')!.id, 'p');
    expect(page('zoom.us', 'Zoom')!.id, 'q');
    expect(page('firefox', 'Firefox'), isNull);
    expect(page(null, null), isNull);
  });

  test('a page from a file never replaces buttons and never brings an allowed script', () {
    final p = pageFromFile(
      DeckPage(
        id: 'p',
        name: 'P',
        buttons: [
          _b('a').copyWith(scriptAllowed: true),
          _b('f', folder: [_b('b').copyWith(scriptAllowed: true)]),
        ],
      ),
      7,
    );
    expect(p.id, 'p7');
    final all = [...p.buttons, ...p.buttons.last.folder!];
    expect({for (final b in all) b.id}.length, 3);
    expect(all.any((b) => b.scriptAllowed || b.id.length == 1), isFalse);
  });
}
