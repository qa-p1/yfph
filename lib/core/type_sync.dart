/// Computes minimal grapheme-cluster text diffs (`back` deletions + inserted `text`)
/// for the phone keyboard's hidden text field (`in.text` messages).
class TypeSync {
  const TypeSync();

  /// Computes the minimal edit from [before] to [after] in visible grapheme clusters.
  /// Returns `null` when both strings are identical.
  ({int back, String text})? change(String before, String after) {
    if (before == after) return null;
    final oldClusters = splitGraphemes(before);
    final newClusters = splitGraphemes(after);

    var prefix = 0;
    final minLen = oldClusters.length < newClusters.length
        ? oldClusters.length
        : newClusters.length;
    while (prefix < minLen && oldClusters[prefix] == newClusters[prefix]) {
      prefix++;
    }

    final back = oldClusters.length - prefix;
    final text = newClusters.sublist(prefix).join();
    if (back == 0 && text.isEmpty) return null;
    return (back: back, text: text);
  }

  /// Applies a [diff] produced by [change] to [current] in grapheme clusters.
  static String apply(String current, ({int back, String text}) diff) {
    final clusters = splitGraphemes(current);
    final keep = (clusters.length - diff.back).clamp(0, clusters.length);
    return '${clusters.sublist(0, keep).join()}${diff.text}';
  }

  /// Splits [input] into user-perceived grapheme clusters (UAX #29 core rules:
  /// CRLF, regional indicator pairs, emoji skin-tone modifiers, ZWJ sequences,
  /// variation selectors, Hangul jamo, combining marks, and Indic vowel signs/virama).
  static List<String> splitGraphemes(String input) {
    if (input.isEmpty) return const [];
    final runes = input.runes.toList(growable: false);
    final out = <String>[];
    var i = 0;
    while (i < runes.length) {
      final buf = StringBuffer()..writeCharCode(runes[i]);
      var prev = runes[i];
      var riCount = _isRegionalIndicator(prev) ? 1 : 0;
      i++;

      while (i < runes.length) {
        final next = runes[i];

        // CRLF stays together.
        if (prev == 0x0D && next == 0x0A) {
          buf.writeCharCode(next);
          prev = next;
          i++;
          break;
        }
        if (prev == 0x0D || prev == 0x0A || next == 0x0D || next == 0x0A) {
          break;
        }

        // Regional indicator flags pair up in 2s.
        if (_isRegionalIndicator(prev) && _isRegionalIndicator(next) && riCount.isOdd) {
          buf.writeCharCode(next);
          prev = next;
          riCount++;
          i++;
          continue;
        }

        // ZWJ joins the following character into the same cluster (emoji ZWJ & Indic).
        if (next == 0x200D) {
          buf.writeCharCode(next);
          prev = next;
          i++;
          if (i < runes.length) {
            buf.writeCharCode(runes[i]);
            prev = runes[i];
            i++;
          }
          continue;
        }

        // Emoji modifiers (Fitzpatrick skin tones), variation selectors, keycap, tag chars.
        if (_isExtend(next)) {
          buf.writeCharCode(next);
          prev = next;
          i++;
          continue;
        }

        // Indic virama / halant joins a consonant conjunct cluster (e.g. Devanagari स + ् + त).
        if (_isIndicLinker(prev) && _isIndicConsonant(next)) {
          buf.writeCharCode(next);
          prev = next;
          i++;
          continue;
        }

        // Hangul Jamo composition sequences.
        if (_joinsHangul(prev, next)) {
          buf.writeCharCode(next);
          prev = next;
          i++;
          continue;
        }

        break;
      }

      out.add(buf.toString());
    }
    return out;
  }

  static bool _isRegionalIndicator(int cp) => cp >= 0x1F1E6 && cp <= 0x1F1FF;

  static bool _isIndicLinker(int cp) =>
      cp == 0x094D || // Devanagari virama
      cp == 0x09CD || // Bengali
      cp == 0x0A4D || // Gurmukhi
      cp == 0x0ACD || // Gujarati
      cp == 0x0B4D || // Oriya
      cp == 0x0BCD || // Tamil
      cp == 0x0C4D || // Telugu
      cp == 0x0CCD || // Kannada
      cp == 0x0D4D; // Malayalam

  static bool _isIndicConsonant(int cp) =>
      (cp >= 0x0915 && cp <= 0x0939) ||
      (cp >= 0x0958 && cp <= 0x095F) ||
      (cp >= 0x0995 && cp <= 0x09B9) ||
      (cp >= 0x0A15 && cp <= 0x0A39) ||
      (cp >= 0x0A95 && cp <= 0x0AB9) ||
      (cp >= 0x0B15 && cp <= 0x0B39) ||
      (cp >= 0x0B95 && cp <= 0x0BB9) ||
      (cp >= 0x0C15 && cp <= 0x0C39) ||
      (cp >= 0x0C95 && cp <= 0x0CB9) ||
      (cp >= 0x0D15 && cp <= 0x0D3A);

  static bool _isExtend(int cp) {
    // Combining Diacritical Marks & Extended/Supplement/Half Marks
    if ((cp >= 0x0300 && cp <= 0x036F) ||
        (cp >= 0x1AB0 && cp <= 0x1AFF) ||
        (cp >= 0x1DC0 && cp <= 0x1DFF) ||
        (cp >= 0x20D0 && cp <= 0x20FF) ||
        (cp >= 0xFE20 && cp <= 0xFE2F)) {
      return true;
    }
    // Zero-width non-joiner
    if (cp == 0x200C) return true;
    // Variation Selectors & Supplement
    if ((cp >= 0xFE00 && cp <= 0xFE0F) || (cp >= 0xE0100 && cp <= 0xE01EF)) {
      return true;
    }
    // Emoji skin-tone modifiers (Fitzpatrick)
    if (cp >= 0x1F3FB && cp <= 0x1F3FF) return true;
    // Emoji tag characters (subdivision flags)
    if (cp >= 0xE0020 && cp <= 0xE007F) return true;
    // Arabic harakat / combining marks
    if ((cp >= 0x0610 && cp <= 0x061A) ||
        (cp >= 0x064B && cp <= 0x065F) ||
        cp == 0x0670 ||
        (cp >= 0x06D6 && cp <= 0x06ED)) {
      return true;
    }
    // Hebrew marks
    if (cp >= 0x0591 && cp <= 0x05C7) return true;
    // Devanagari / Indic dependent vowel signs, nukta, chandrabindu, anusvara, visarga, virama
    if ((cp >= 0x0900 && cp <= 0x0903) ||
        cp == 0x093A ||
        cp == 0x093B ||
        cp == 0x093C ||
        (cp >= 0x093E && cp <= 0x094F) ||
        (cp >= 0x0951 && cp <= 0x0957) ||
        (cp >= 0x0962 && cp <= 0x0963)) {
      return true;
    }
    // Japanese voiced/semi-voiced combining marks
    if (cp == 0x3099 || cp == 0x309A || cp == 0xFF9E || cp == 0xFF9F) {
      return true;
    }
    return false;
  }

  static bool _joinsHangul(int prev, int next) {
    final prevL = prev >= 0x1100 && prev <= 0x115F;
    final prevV = prev >= 0x1160 && prev <= 0x11A7;
    final prevLV = prev >= 0xAC00 && prev <= 0xD7A3 && (prev - 0xAC00) % 28 == 0;
    final prevLVT = prev >= 0xAC00 && prev <= 0xD7A3 && (prev - 0xAC00) % 28 != 0;
    final nextL = next >= 0x1100 && next <= 0x115F;
    final nextV = next >= 0x1160 && next <= 0x11A7;
    final nextT = next >= 0x11A8 && next <= 0x11FF;
    return (prevL && (nextL || nextV)) ||
        ((prevV || prevLV) && (nextV || nextT)) ||
        (prevLVT && nextT);
  }
}
