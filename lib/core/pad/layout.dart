import 'dart:convert';
import 'dart:ui';

import 'package:yfph/core/failure.dart';

/// One control part in a customizable gamepad layout (G2).
/// Coordinates in [at] are normalized `[0..1]` fractions of the landscape play canvas.
class PadPart {
  const PadPart({required this.kind, required this.at, this.args = const {}});

  final String kind;
  final Rect at;
  final Map<String, Object?> args;

  Map<String, Object?> toJson() => {
    'kind': kind,
    'x': at.left,
    'y': at.top,
    'w': at.width,
    'h': at.height,
    if (args.isNotEmpty) 'args': args,
  };

  factory PadPart.fromJson(Map<String, Object?> j) {
    final kind = j['kind'];
    final x = j['x'];
    final y = j['y'];
    final w = j['w'];
    final h = j['h'];
    if (kind is! String || x is! num || y is! num || w is! num || h is! num) {
      throw const FormatException('Invalid layout part');
    }
    return PadPart(
      kind: kind,
      at: Rect.fromLTWH(x.toDouble(), y.toDouble(), w.toDouble(), h.toDouble()),
      args: (j['args'] as Map<String, Object?>?) ?? const {},
    );
  }
}

/// Customizable gamepad layout supporting 8 px grid editing (min 44 px), overlap checks across
/// 568×320 to 1024×768, and QR code sharing (G2).
class PadLayout {
  const PadLayout({required this.id, required this.name, required this.parts});

  final String id;
  final String name;
  final List<PadPart> parts;

  static const qrPrefix = 'yfph-layout:v1:';

  Map<String, Object?> toJson() => {
    'id': id,
    'name': name,
    'parts': [for (final p in parts) p.toJson()],
  };

  factory PadLayout.fromJson(Map<String, Object?> j) {
    final id = j['id'];
    final name = j['name'];
    final rawParts = j['parts'];
    if (id is! String || name is! String || rawParts is! List) {
      throw const FormatException('Invalid layout object');
    }
    return PadLayout(
      id: id,
      name: name,
      parts: [
        for (final item in rawParts)
          if (item is Map<String, Object?>)
            PadPart.fromJson(item)
          else
            throw const FormatException('Invalid part entry'),
      ],
    );
  }

  /// Resolves every part's pixel rectangle inside [canvas], enforcing the 44 px minimum size.
  List<Rect> resolveRects(Size canvas) => [
    for (final p in parts)
      Rect.fromLTWH(
        p.at.left * canvas.width,
        p.at.top * canvas.height,
        (p.at.width * canvas.width).clamp(44.0, canvas.width),
        (p.at.height * canvas.height).clamp(44.0, canvas.height),
      ),
  ];

  /// Returns true when every control fits inside [canvas] without overlapping any other control.
  bool fitsWithoutOverlap(Size canvas) {
    final rects = resolveRects(canvas);
    for (var i = 0; i < rects.length; i++) {
      final a = rects[i];
      if (a.left < -0.5 ||
          a.top < -0.5 ||
          a.right > canvas.width + 0.5 ||
          a.bottom > canvas.height + 0.5) {
        return false;
      }
      for (var j = i + 1; j < rects.length; j++) {
        if (a.overlaps(rects[j])) {
          return false;
        }
      }
    }
    return true;
  }

  /// Snaps an edited control rect onto an 8 px grid with minimum 44 px width & height.
  static Rect snapToGrid(Rect raw, Size canvas, {double grid = 8.0, double minSize = 44.0}) {
    double snap(double v) => (v / grid).round() * grid;
    final w = snap(raw.width).clamp(minSize, canvas.width);
    final h = snap(raw.height).clamp(minSize, canvas.height);
    final left = snap(raw.left).clamp(0.0, (canvas.width - w).clamp(0.0, canvas.width));
    final top = snap(raw.top).clamp(0.0, (canvas.height - h).clamp(0.0, canvas.height));
    return Rect.fromLTWH(left, top, w, h);
  }

  /// Encodes this layout into a compact QR payload string.
  String toQrPayload() {
    final encoded = base64Url.encode(utf8.encode(jsonEncode(toJson())));
    return '$qrPrefix$encoded';
  }

  /// Decodes a shared QR payload or returns a plain-language [AppFailure].
  static (PadLayout?, AppFailure?) fromQrPayload(String raw) {
    if (!raw.startsWith(qrPrefix)) {
      return (
        null,
        const AppFailure(FailureCode.notOurs, 'That QR code is not a yfph game layout.'),
      );
    }
    try {
      final bytes = base64Url.decode(raw.substring(qrPrefix.length));
      final map = jsonDecode(utf8.decode(bytes));
      if (map is! Map<String, Object?>) {
        throw const FormatException('Expected map');
      }
      return (PadLayout.fromJson(map), null);
    } catch (_) {
      return (
        null,
        const AppFailure(
          FailureCode.notOurs,
          'This game layout code is damaged and could not be imported.',
        ),
      );
    }
  }
}
