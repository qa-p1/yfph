/// What a QR code or barcode is for, in words, and what should be typed for it.
class CodeMeaning {
  const CodeMeaning(this.kind, this.title, this.typed, {this.link, this.verb = 'Type it'});

  final CodeKind kind;

  /// `Wi-Fi “Home 5G”`.
  final String title;

  /// What goes to the cursor.
  final String typed;

  /// A website to open instead.
  final String? link;

  /// What the button does: `Type the password`.
  final String verb;

  static String _short(String s) {
    final one = s.trim().replaceAll(RegExp(r'\s+'), ' ');
    return one.length > 42 ? '${one.substring(0, 40).trimRight()}…' : one;
  }

  /// `S:Home\;5G;P:x;` as a map. A backslash keeps the next letter as it is.
  static Map<String, String> _fields(String s) {
    final out = <String, String>{};
    final b = StringBuffer();
    String? key;
    void end() {
      final k = key;
      if (k != null && !out.containsKey(k)) out[k] = b.toString();
      key = null;
      b.clear();
    }

    for (var i = 0; i < s.length; i++) {
      final c = s[i];
      if (c == r'\' && i + 1 < s.length) {
        b.write(s[++i]);
      } else if (c == ':' && key == null) {
        key = b.toString().toUpperCase();
        b.clear();
      } else if (c == ';') {
        end();
      } else {
        b.write(c);
      }
    }
    end();
    return out;
  }

  /// One line of a vCard or a calendar entry, without what stands after a semicolon in its name.
  static String? _line(String s, String name) {
    for (final l in s.split(RegExp(r'\r?\n'))) {
      final at = l.indexOf(':');
      if (at > 0 && l.substring(0, at).split(';').first.toUpperCase() == name) {
        final v = l
            .substring(at + 1)
            .replaceAll(r'\,', ',')
            .replaceAll(r'\;', ';')
            .replaceAll(r'\n', ' ')
            .trim();
        if (v.isNotEmpty) return v;
      }
    }
    return null;
  }

  /// The last digit of a shop's barcode belongs to the ones before.
  static bool _isProduct(String s) {
    if (!const {8, 12, 13, 14}.contains(s.length) || !RegExp(r'^\d+$').hasMatch(s)) return false;
    var sum = 0;
    for (var i = 1; i < s.length; i++) {
      final d = s.codeUnitAt(s.length - 1 - i) - 48;
      sum += i.isOdd ? d * 3 : d;
    }
    return (10 - sum % 10) % 10 == s.codeUnitAt(s.length - 1) - 48;
  }

  factory CodeMeaning.of(String raw) {
    final low = raw.trim().toLowerCase();
    if (low.startsWith('wifi:')) {
      final f = _fields(raw.trim().substring(5));
      final name = f['S'] ?? '';
      final pass = f['P'] ?? '';
      return CodeMeaning(
        CodeKind.wifi,
        'Wi-Fi “${_short(name)}”',
        pass.isEmpty ? name : pass,
        verb: pass.isEmpty ? 'Type the name' : 'Type the password',
      );
    }
    if (low.startsWith('http://') || low.startsWith('https://')) {
      final host = Uri.tryParse(raw.trim())?.host ?? '';
      if (host.isNotEmpty) {
        return CodeMeaning(CodeKind.link, 'Website $host', raw.trim(), link: raw.trim());
      }
    }
    if (low.startsWith('begin:vcard')) {
      final name = _line(raw, 'FN') ?? _line(raw, 'N')?.split(';').reversed.join(' ').trim();
      final all = [name, _line(raw, 'TEL'), _line(raw, 'EMAIL')].nonNulls;
      return CodeMeaning(CodeKind.contact, 'Contact ${_short(name ?? '')}'.trim(), all.join('\n'));
    }
    if (low.startsWith('mecard:')) {
      final f = _fields(raw.trim().substring(7));
      final name = f['N']?.split(',').reversed.join(' ').trim();
      final all = [name, f['TEL'], f['EMAIL']].nonNulls;
      return CodeMeaning(CodeKind.contact, 'Contact ${_short(name ?? '')}'.trim(), all.join('\n'));
    }
    if (low.startsWith('begin:vevent') || low.startsWith('begin:vcalendar')) {
      final what = _line(raw, 'SUMMARY') ?? '';
      return CodeMeaning(CodeKind.event, 'Event ${_short(what)}'.trim(), what);
    }
    for (final (start, kind, word) in const [
      ('mailto:', CodeKind.mail, 'Email'),
      ('tel:', CodeKind.phone, 'Phone number'),
      ('smsto:', CodeKind.phone, 'Message to'),
      ('sms:', CodeKind.phone, 'Message to'),
      ('geo:', CodeKind.place, 'Place'),
    ]) {
      if (!low.startsWith(start)) continue;
      final v = raw.trim().substring(start.length).split(RegExp('[?:]')).first;
      return CodeMeaning(kind, '$word ${_short(v)}', v);
    }
    final digits = raw.trim();
    if (_isProduct(digits)) {
      final book = digits.length == 13 && RegExp('^97[89]').hasMatch(digits);
      return CodeMeaning(CodeKind.product, '${book ? 'Book' : 'Product'} $digits', digits);
    }
    return CodeMeaning(CodeKind.text, 'Text “${_short(raw)}”', raw);
  }
}

enum CodeKind { wifi, link, contact, event, mail, phone, place, product, text }
