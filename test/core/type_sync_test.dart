import 'package:flutter_test/flutter_test.dart';
import 'package:yfph/core/type_sync.dart';

void main() {
  const sync = TypeSync();

  String replay(List<String> states) {
    var remote = '';
    var prev = '';
    for (final next in states) {
      final diff = sync.change(prev, next);
      if (diff != null) {
        remote = TypeSync.apply(remote, diff);
      }
      prev = next;
    }
    return remote;
  }

  test('typing character by character produces exact text', () {
    final steps = ['H', 'He', 'Hel', 'Hell', 'Hello', 'Hello!'];
    expect(replay(steps), 'Hello!');
    expect(sync.change('same', 'same'), isNull);
  });

  test('autocorrect rewrites the last word minimally', () {
    final diff = sync.change('Meet at teh', 'Meet at the ');
    expect(diff, isNotNull);
    expect(diff!.back, 2); // 'eh'
    expect(diff.text, 'he ');
    expect(TypeSync.apply('Meet at teh', diff), 'Meet at the ');
  });

  test('voice typing adds a whole sentence in one step', () {
    final diff = sync.change('Notes: ', 'Notes: Call Alex at five.');
    expect(diff, (back: 0, text: 'Call Alex at five.'));
    expect(TypeSync.apply('Notes: ', diff!), 'Notes: Call Alex at five.');
  });

  test('deleting an emoji with a skin tone counts as one grapheme cluster', () {
    final before = 'Great 👍🏽';
    final after = 'Great ';
    final diff = sync.change(before, after);
    expect(diff, (back: 1, text: ''));
    expect(TypeSync.apply(before, diff!), after);

    // ZWJ family emoji also deletes as one cluster
    const zwj = 'Hi 👨‍👩‍👧‍👦';
    final zwjDiff = sync.change(zwj, 'Hi ');
    expect(zwjDiff, (back: 1, text: ''));
    expect(TypeSync.apply(zwj, zwjDiff!), 'Hi ');
  });

  test('Hindi, Arabic, and Japanese IME typing in progress round-trips identically', () {
    final hindi = ['न', 'नम', 'नमस', 'नमस्', 'नमस्त', 'नमस्ते'];
    expect(replay(hindi), 'नमस्ते');

    final arabic = ['م', 'مر', 'مرح', 'مرحب', 'مرحبا', 'مَرْحَبًا'];
    expect(replay(arabic), 'مَرْحَبًا');

    // Japanese romaji -> hiragana -> kanji composition
    final japanese = ['k', 'ko', 'こ', 'こん', 'こんn', 'こんに', 'こんにち', 'こんにちは', '今日は'];
    expect(replay(japanese), '今日は');

    // Full spec string from C2 Done-when
    final mixed = ['C', 'Ca', 'Caf', 'Café', 'Café ☕', 'Café ☕ ', 'Café ☕ नमस्ते'];
    expect(replay(mixed), 'Café ☕ नमस्ते');
  });

  test('40 characters typed rapidly arrive in exact order', () {
    const target = 'The quick brown fox jumps over 123456789';
    expect(target.length, 40);
    final steps = [for (var i = 1; i <= target.length; i++) target.substring(0, i)];
    final diffs = <({int back, String text})>[];
    var prev = '';
    for (final next in steps) {
      final d = sync.change(prev, next);
      if (d != null) diffs.add(d);
      prev = next;
    }
    expect(diffs.length, 40);
    var out = '';
    for (final d in diffs) {
      out = TypeSync.apply(out, d);
    }
    expect(out, target);
  });
}
