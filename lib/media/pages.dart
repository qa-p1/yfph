import 'dart:convert';

import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:yfph/core/bridge/api.dart' as frb;
import 'package:yfph/core/models.dart';
import 'package:yfph/core/phone_system.dart';
import 'package:yfph/media/phone_media.dart';
import 'package:yfph/media/snapper.dart';
import 'package:yfph/ui/sample_desk.dart';

/// Eight numbers from 0 to 1: x and y of the corners from the top left with the clock.
typedef Corners = List<double>;

/// One scanned page.
@immutable
class ScanPage {
  const ScanPage({
    required this.photo,
    required this.corners,
    required this.white,
    required this.jpg,
    required this.width,
    required this.height,
  });

  /// The photo it was made of, so that it can be made again another way.
  final Uint8List photo;
  final Corners corners;

  /// The paper was made white and the writing dark.
  final bool white;
  final Uint8List jpg;
  final int width;
  final int height;
}

/// Finds sheets of paper, makes flat pages of them and reads what they say. All on this phone.
abstract class PageTools {
  /// The corners of the sheet, or null. It remembers the last picture.
  Future<Corners?> look(Grey g);
  Future<void> forget();
  Future<ScanPage> make(Uint8List photo, Corners corners, {required bool white});
  Future<Uint8List> pdf(List<ScanPage> pages);

  /// The words in a picture, with a new line where there is one.
  Future<String> read(Uint8List picture);
}

final pageToolsProvider = Provider<PageTools>(
  (ref) => ref.watch(phoneMediaProvider) == null ? SamplePageTools() : const RealPageTools(),
);

class RealPageTools implements PageTools {
  const RealPageTools();

  @override
  Future<Corners?> look(Grey g) async {
    final c = await frb.pageLook(grey: g.px, width: g.w, height: g.h);
    return c.length == 8 ? c.toList() : null;
  }

  @override
  Future<void> forget() => frb.pageForget();

  @override
  Future<ScanPage> make(Uint8List photo, Corners corners, {required bool white}) async {
    final p = await frb.pageMake(photo: photo, at: corners, white: white);
    if (p == null) {
      throw const AppFailure(FailureCode.refused, 'The photo did not work. Try again.');
    }
    return ScanPage(
      photo: photo,
      corners: corners,
      white: white,
      jpg: p.jpg,
      width: p.width,
      height: p.height,
    );
  }

  @override
  Future<Uint8List> pdf(List<ScanPage> pages) => frb.pagePdf(
    pages: [for (final p in pages) frb.PagePicture(jpg: p.jpg, width: p.width, height: p.height)],
  );

  @override
  Future<String> read(Uint8List picture) async {
    final got = await PhoneSystem.instance.call<List<Object?>>('read_text', picture);
    if (got == null) {
      throw const AppFailure(FailureCode.notSupported, 'The text could not be read. Try again.');
    }
    return [
      for (final l in got)
        if (l is Map) '${l['text']}'.trim(),
    ].where((l) => l.isNotEmpty).join('\n');
  }
}

/// What made-up devices see.
class SamplePageTools implements PageTools {
  /// One white point.
  static final _white = base64Decode(
    'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAAAAAA6fptVAAAACklEQVR4nGP4DwABAQEAsfl/xgAAAABJRU5ErkJggg==',
  );

  @override
  Future<Corners?> look(Grey g) async => sampleCorners;
  @override
  Future<void> forget() async {}
  @override
  Future<ScanPage> make(Uint8List photo, Corners corners, {required bool white}) async =>
      ScanPage(photo: photo, corners: corners, white: white, jpg: _white, width: 210, height: 297);
  @override
  Future<Uint8List> pdf(List<ScanPage> pages) async => Uint8List(8);
  @override
  Future<String> read(Uint8List picture) async =>
      'Quarterly report\nSales went up by a fifth, mostly in autumn.';
}

/// Says when to take a photo by itself: the page lies still, and it is not the one that was just
/// taken.
class SteadyPage {
  SteadyPage({this.looks = 6});

  /// It has to lie still for so many looks.
  final int looks;

  Corners? _last;
  Uint8List? _before;
  Uint8List? _taken;
  int _still = 0;

  static double _change(Uint8List a, Uint8List b) {
    if (a.length != b.length || a.isEmpty) return 255;
    var sum = 0;
    var n = 0;
    for (var i = 0; i < a.length; i += 7) {
      sum += (a[i] - b[i]).abs();
      n++;
    }
    return sum / n;
  }

  /// True once for each page.
  bool look(Corners? at, Uint8List grey) {
    final (last, before) = (_last, _before);
    _last = at;
    _before = grey;
    // Another picture than the one that was taken: a hand, or the next page.
    if (_taken case final t? when _change(t, grey) > 9) _taken = null;
    final calm =
        at != null &&
        last != null &&
        before != null &&
        _change(before, grey) < 5 &&
        [for (var i = 0; i < 8; i++) (at[i] - last[i]).abs()].every((d) => d < 0.012);
    _still = calm ? _still + 1 : 0;
    if (_still < looks || _taken != null) return false;
    taken();
    return true;
  }

  /// This page was taken by hand.
  void taken() {
    _taken = _before;
    _still = 0;
  }
}
