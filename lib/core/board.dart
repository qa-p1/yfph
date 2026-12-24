import 'dart:convert';
import 'dart:math' as math;
import 'dart:typed_data';
import 'dart:ui';

import 'package:flutter/foundation.dart';

/// The pens of a board, by name. The colours come from the kit.
const boardInks = ['ink', 'cobalt', 'brick', 'pine', 'sun'];

/// One line on a board. The board is 1 wide, and points are x, y and pressure in a row.
class Stroke {
  Stroke({required this.id, required this.ink, required this.width, List<double>? points})
    : points = points ?? [];

  factory Stroke.fromJson(Map<Object?, Object?> j) => Stroke(
    id: (j['id'] as num?)?.toInt() ?? 0,
    ink: j['ink'] as String? ?? 'ink',
    width: (j['w'] as num?)?.toDouble() ?? 0.004,
    points: _numbers(j['pts']),
  );

  final int id;
  final String ink;
  final double width;
  final List<double> points;

  int get length => points.length ~/ 3;
  Offset at(int i) => Offset(points[i * 3], points[i * 3 + 1]);

  /// How wide the line is at a point: thin when touched lightly.
  double widthAt(int i) => width * (0.35 + 1.1 * points[i * 3 + 2]);

  Map<String, Object?> toJson() => {
    'id': id,
    'ink': ink,
    'w': width,
    'pts': [for (final p in points) (p * 10000).roundToDouble() / 10000],
  };

  Rect get bounds {
    var r = at(0) & Size.zero;
    for (var i = 0; i < length; i++) {
      r = r.expandToInclude(Rect.fromCircle(center: at(i), radius: widthAt(i) / 2));
    }
    return r;
  }

  bool near(Offset p, double reach) {
    for (var i = 0; i < length; i++) {
      final a = at(i);
      final b = i == 0 ? a : at(i - 1);
      final d = b - a;
      final t = d.distanceSquared == 0
          ? 0.0
          : (((p - a).dx * d.dx + (p - a).dy * d.dy) / d.distanceSquared).clamp(0.0, 1.0);
      if ((a + d * t - p).distance < reach + widthAt(i) / 2) return true;
    }
    return false;
  }
}

List<double> _numbers(Object? v) => [
  if (v is List)
    for (final n in v)
      if (n is num) n.toDouble(),
];

/// A whiteboard: lines, undo and redo. Every change is told to [onChange] in a form that
/// [apply] on another device understands.
class Board extends ChangeNotifier {
  Board({this.ratio = 1.5, this.onChange});

  /// Width by height.
  double ratio;
  void Function(Map<String, Object?> change)? onChange;

  final List<Stroke> strokes = [];

  /// Changes that can be taken back, each as what was there before and what came.
  final List<({List<(int, Stroke)> gone, List<Stroke> came})> _done = [];
  final List<({List<(int, Stroke)> gone, List<Stroke> came})> _undone = [];
  Stroke? _open;
  int _sent = 0;
  int _next = 1;

  bool get canUndo => _done.isNotEmpty;
  bool get canRedo => _undone.isNotEmpty;
  bool get isEmpty => strokes.isEmpty;

  void begin(String ink, double width, Offset at, double pressure) {
    final s = Stroke(id: _next++, ink: ink, width: width)..points.addAll([at.dx, at.dy, pressure]);
    _open = s;
    strokes.add(s);
    _sent = 1;
    onChange?.call({'do': 'stroke', 's': s.toJson()});
    notifyListeners();
  }

  void more(Offset at, double pressure) {
    final s = _open;
    if (s == null) return;
    // Points closer than a hair add nothing.
    if ((s.at(s.length - 1) - at).distance < 0.0008) return;
    s.points.addAll([at.dx, at.dy, pressure]);
    if (s.length - _sent >= 4) _flush();
    notifyListeners();
  }

  void _flush() {
    final s = _open;
    if (s == null || s.length == _sent) return;
    onChange?.call({'do': 'more', 'id': s.id, 'pts': s.points.sublist(_sent * 3)});
    _sent = s.length;
  }

  void end() {
    final s = _open;
    if (s == null) return;
    _flush();
    _open = null;
    _done.add((gone: const [], came: [s]));
    _undone.clear();
    notifyListeners();
  }

  /// Rubs out the lines at a point.
  void erase(Offset at, double reach) => _drop([
    for (final (i, s) in strokes.indexed)
      if (s.near(at, reach)) (i, s),
  ]);

  void clear() => _drop([for (final (i, s) in strokes.indexed) (i, s)]);

  void _drop(List<(int, Stroke)> gone) {
    if (gone.isEmpty) return;
    _swap(gone: gone, came: const []);
    _done.add((gone: gone, came: const []));
    _undone.clear();
  }

  void _swap({required List<(int, Stroke)> gone, required List<Stroke> came}) {
    final ids = {for (final g in gone) g.$2.id};
    strokes
      ..removeWhere((s) => ids.contains(s.id))
      ..addAll(came);
    if (ids.isNotEmpty) onChange?.call({'do': 'drop', 'ids': ids.toList()});
    for (final s in came) {
      onChange?.call({'do': 'stroke', 's': s.toJson()});
    }
    notifyListeners();
  }

  void undo() {
    if (_done.isEmpty) return;
    final c = _done.removeLast();
    _undone.add(c);
    final ids = {for (final s in c.came) s.id};
    strokes.removeWhere((s) => ids.contains(s.id));
    if (ids.isNotEmpty) onChange?.call({'do': 'drop', 'ids': ids.toList()});
    for (final (i, s) in c.gone) {
      strokes.insert(i.clamp(0, strokes.length), s);
      onChange?.call({'do': 'stroke', 's': s.toJson(), 'at': i});
    }
    notifyListeners();
  }

  void redo() {
    if (_undone.isEmpty) return;
    final c = _undone.removeLast();
    _done.add(c);
    _swap(gone: c.gone, came: c.came);
  }

  /// Everything there is, for a device that starts to look.
  Iterable<Map<String, Object?>> whole() sync* {
    yield {'do': 'open', 'ratio': ratio};
    for (final s in strokes) {
      yield {'do': 'stroke', 's': s.toJson()};
    }
  }

  /// Follows a board on another device.
  void apply(Map<String, Object?> c) {
    switch (c['do']) {
      case 'open':
        strokes.clear();
        ratio = (c['ratio'] as num?)?.toDouble() ?? ratio;
      case 'stroke':
        if (c['s'] case final Map<Object?, Object?> j) {
          final s = Stroke.fromJson(j);
          if (s.length == 0) return;
          final at = (c['at'] as num?)?.toInt() ?? strokes.length;
          strokes.insert(at.clamp(0, strokes.length), s);
        }
      case 'more':
        strokes.where((s) => s.id == c['id']).firstOrNull?.points.addAll(_numbers(c['pts']));
      case 'drop':
        final ids = c['ids'] is List ? {...c['ids']! as List<Object?>} : const <Object?>{};
        strokes.removeWhere((s) => ids.contains(s.id));
    }
    notifyListeners();
  }

  /// Draws every line on a page [width] wide.
  void paint(Canvas canvas, double width, Color Function(String ink) color) {
    for (final s in strokes) {
      paintStroke(canvas, s, width, color(s.ink));
    }
  }

  static void paintStroke(Canvas canvas, Stroke s, double scale, Color color) {
    final paint = Paint()
      ..color = color
      ..strokeCap = StrokeCap.round
      ..isAntiAlias = true;
    if (s.length == 1) {
      canvas.drawCircle(s.at(0) * scale, s.widthAt(0) * scale / 2, paint);
      return;
    }
    for (var i = 1; i < s.length; i++) {
      paint.strokeWidth = (s.widthAt(i) + s.widthAt(i - 1)) / 2 * scale;
      canvas.drawLine(s.at(i - 1) * scale, s.at(i) * scale, paint);
    }
  }

  /// The board as a PNG, [pixels] wide. With [tight] only the lines, on nothing.
  Future<Uint8List> png(
    Color Function(String ink) color, {
    Color? paper,
    int pixels = 2400,
    bool tight = false,
  }) async {
    var r = Rect.fromLTWH(0, 0, 1, 1 / ratio);
    if (tight && strokes.isNotEmpty) {
      r = strokes.map((s) => s.bounds).reduce((a, b) => a.expandToInclude(b)).inflate(0.01);
    }
    final scale = pixels / r.width;
    final rec = PictureRecorder();
    final canvas = Canvas(rec);
    if (paper != null) canvas.drawPaint(Paint()..color = paper);
    canvas.translate(-r.left * scale, -r.top * scale);
    paint(canvas, scale, color);
    final pic = rec.endRecording();
    final image = await pic.toImage(pixels, math.max(1, (r.height * scale).round()));
    pic.dispose();
    final bytes = await image.toByteData(format: ImageByteFormat.png);
    image.dispose();
    return bytes!.buffer.asUint8List();
  }

  /// The board as one page of lines, sharp at any size.
  Uint8List pdf(Color Function(String ink) color, {required Color paper}) {
    const w = 842.0;
    final h = w / ratio;
    final b = StringBuffer();
    String n(double v) => v.toStringAsFixed(2);
    String rgb(Color c) => '${n(c.r)} ${n(c.g)} ${n(c.b)}';
    b
      ..writeln('${rgb(paper)} rg 0 0 ${n(w)} ${n(h)} re f')
      ..writeln('1 J 1 j');
    for (final s in strokes) {
      b.writeln('${rgb(color(s.ink))} RG');
      for (var i = s.length == 1 ? 0 : 1; i < s.length; i++) {
        final a = s.at(i == 0 ? 0 : i - 1) * w;
        final e = s.at(i) * w;
        b.writeln(
          '${n(s.widthAt(i) * w)} w ${n(a.dx)} ${n(h - a.dy)} m ${n(e.dx)} ${n(h - e.dy)} l S',
        );
      }
    }
    return (Pdf()..page(w, h, b.toString())).finish();
  }
}

/// Writes small PDF files: pages of lines, or of one photo each.
class Pdf {
  final _pages = <({double w, double h, List<int> body, Uint8List? jpeg, int pw, int ph})>[];

  /// A page from drawing commands of the PDF language.
  void page(double w, double h, String body) =>
      _pages.add((w: w, h: h, body: latin1.encode(body), jpeg: null, pw: 0, ph: 0));

  /// A page that is filled by a JPEG of [pixelWidth] by [pixelHeight], as wide as A4.
  void photo(Uint8List jpeg, int pixelWidth, int pixelHeight) {
    final tall = pixelHeight >= pixelWidth;
    final w = tall ? 595.0 : 842.0;
    final h = w * pixelHeight / pixelWidth;
    final body = 'q ${w.toStringAsFixed(2)} 0 0 ${h.toStringAsFixed(2)} 0 0 cm /P Do Q';
    _pages.add((
      w: w,
      h: h,
      body: latin1.encode(body),
      jpeg: jpeg,
      pw: pixelWidth,
      ph: pixelHeight,
    ));
  }

  Uint8List finish() {
    final out = BytesBuilder(copy: false);
    final at = <int>[];
    void text(String s) => out.add(latin1.encode(s));
    void object(String head, [List<int>? stream]) {
      at.add(out.length);
      text('${at.length} 0 obj\n$head\n');
      if (stream != null) {
        text('stream\n');
        out.add(stream);
        text('\nendstream\n');
      }
      text('endobj\n');
    }

    text('%PDF-1.4\n');
    // Objects: 1 the book, 2 its pages, then three for every page.
    final kids = [for (var i = 0; i < _pages.length; i++) '${3 + i * 3} 0 R'].join(' ');
    object('<< /Type /Catalog /Pages 2 0 R >>');
    object('<< /Type /Pages /Kids [$kids] /Count ${_pages.length} >>');
    for (final (i, p) in _pages.indexed) {
      final n = 3 + i * 3;
      final size = '${p.w.toStringAsFixed(2)} ${p.h.toStringAsFixed(2)}';
      final uses = p.jpeg == null ? '' : '/XObject << /P ${n + 2} 0 R >>';
      object(
        '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 $size] '
        '/Contents ${n + 1} 0 R /Resources << $uses >> >>',
      );
      object('<< /Length ${p.body.length} >>', p.body);
      final jpeg = p.jpeg;
      if (jpeg == null) {
        object('<< >>');
      } else {
        object(
          '<< /Type /XObject /Subtype /Image /Width ${p.pw} /Height ${p.ph} '
          '/ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode '
          '/Length ${jpeg.length} >>',
          jpeg,
        );
      }
    }
    final table = out.length;
    text('xref\n0 ${at.length + 1}\n0000000000 65535 f \n');
    for (final a in at) {
      text('${a.toString().padLeft(10, '0')} 00000 n \n');
    }
    text('trailer\n<< /Size ${at.length + 1} /Root 1 0 R >>\nstartxref\n$table\n%%EOF\n');
    return out.takeBytes();
  }
}
