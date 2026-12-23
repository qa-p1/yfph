import 'dart:math' as math;
import 'dart:typed_data';

/// What a phone that watches can play to calm. Made by the app itself, so there is nothing to
/// download.
enum Lullaby {
  box('Music box'),
  rain('Rain'),
  heart('Heartbeat');

  const Lullaby(this.label);
  final String label;

  static Lullaby? of(Object? name) => values.asNameMap()[name];
}

const _rate = 22050;

/// Brahms' lullaby: half tones above C5 and how many eighths each lasts. A rest is null.
const _brahms = <(int?, int)>[
  (4, 1), (4, 1), (7, 3), (4, 1), (4, 2), (7, 4), //
  (4, 1), (7, 1), (12, 2), (11, 3), (9, 1), (9, 2), (7, 2), //
  (2, 1), (4, 1), (5, 2), (2, 2), (2, 1), (4, 1), (5, 4), //
  (2, 1), (5, 1), (11, 1), (9, 1), (7, 2), (11, 2), (12, 4), //
  (0, 1), (0, 1), (12, 4), (9, 1), (5, 1), (7, 4), //
  (4, 1), (0, 1), (5, 2), (7, 2), (9, 2), (7, 4), //
  (0, 1), (0, 1), (12, 4), (9, 1), (5, 1), (7, 4), //
  (4, 1), (0, 1), (5, 2), (4, 2), (2, 2), (0, 4), (null, 6),
];

/// The sound as a WAVE file that can play again and again without a click.
Uint8List lullabyWav(Lullaby which) {
  final pcm = switch (which) {
    Lullaby.box => _box(),
    Lullaby.rain => _rain(),
    Lullaby.heart => _heart(),
  };
  final out = ByteData(44 + pcm.length * 2);
  void word(int at, String s) {
    for (var i = 0; i < 4; i++) {
      out.setUint8(at + i, s.codeUnitAt(i));
    }
  }

  word(0, 'RIFF');
  out.setUint32(4, 36 + pcm.length * 2, Endian.little);
  word(8, 'WAVE');
  word(12, 'fmt ');
  out
    ..setUint32(16, 16, Endian.little)
    ..setUint16(20, 1, Endian.little)
    ..setUint16(22, 1, Endian.little)
    ..setUint32(24, _rate, Endian.little)
    ..setUint32(28, _rate * 2, Endian.little)
    ..setUint16(32, 2, Endian.little)
    ..setUint16(34, 16, Endian.little);
  word(36, 'data');
  out.setUint32(40, pcm.length * 2, Endian.little);
  for (var i = 0; i < pcm.length; i++) {
    out.setInt16(44 + i * 2, (pcm[i].clamp(-1.0, 1.0) * 32000).round(), Endian.little);
  }
  return out.buffer.asUint8List();
}

Float64List _box() {
  const eighth = 0.36;
  final long = _brahms.fold(0, (n, t) => n + t.$2) * eighth;
  final out = Float64List((long * _rate).round());
  var at = 0.0;
  for (final (tone, n) in _brahms) {
    if (tone != null) {
      final hz = 523.25 * math.pow(2, tone / 12);
      final from = (at * _rate).round();
      // A tooth of a comb: bright at first, then only its first tone. Its end reaches over the
      // end of the tune into the beginning.
      for (var i = 0; i < _rate * 2; i++) {
        final t = i / _rate;
        final v =
            math.sin(2 * math.pi * hz * t) * math.exp(-t * 2.4) +
            0.35 * math.sin(2 * math.pi * hz * 2.76 * t) * math.exp(-t * 7) +
            0.12 * math.sin(2 * math.pi * hz * 5.4 * t) * math.exp(-t * 16);
        out[(from + i) % out.length] += v * 0.3 * math.min(1, t * 400);
      }
    }
    at += n * eighth;
  }
  return out;
}

Float64List _rain() {
  const secs = 16;
  const over = _rate;
  final r = math.Random(7);
  final raw = Float64List(secs * _rate + over);
  var low = 0.0, lower = 0.0;
  for (var i = 0; i < raw.length; i++) {
    final white = r.nextDouble() * 2 - 1;
    low += (white - low) * 0.35;
    lower += (low - lower) * 0.03;
    raw[i] = (low - lower) * 0.42;
  }
  // Single drops.
  for (var n = 0; n < secs * 14; n++) {
    final from = r.nextInt(raw.length - 600);
    final hz = 1200 + r.nextDouble() * 2600;
    final loud = 0.03 + r.nextDouble() * 0.08;
    for (var i = 0; i < 600; i++) {
      raw[from + i] += math.sin(2 * math.pi * hz * i / _rate) * math.exp(-i / 90) * loud;
    }
  }
  return _seamless(raw, over);
}

/// The end runs into the beginning.
Float64List _seamless(Float64List raw, int over) {
  final n = raw.length - over;
  final out = Float64List.sublistView(raw, 0, n);
  for (var i = 0; i < over; i++) {
    final k = i / over;
    out[i] = raw[i] * math.sqrt(k) + raw[n + i] * math.sqrt(1 - k);
  }
  return out;
}

Float64List _heart() {
  // Sixty-two beats a minute, sixteen of them.
  const beat = 60 / 62;
  final out = Float64List((16 * beat * _rate).round());
  void thump(double at, double hz, double loud) {
    for (var i = 0; i < _rate ~/ 3; i++) {
      final t = i / _rate;
      final v = math.sin(2 * math.pi * (hz * t - 14 * t * t)) * math.exp(-t * 17);
      out[((at * _rate).round() + i) % out.length] += v * loud * math.min(1, t * 180);
    }
  }

  for (var n = 0; n < 16; n++) {
    thump(n * beat, 62, 0.95);
    thump(n * beat + 0.31, 74, 0.6);
  }
  return out;
}
