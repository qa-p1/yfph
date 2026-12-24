import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:path_provider/path_provider.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/ui/topic.dart';

/// One photo of a film.
@immutable
class Shot {
  const Shot(this.n, this.file);

  /// Its name on the computer. It stays the same when others are taken out.
  final int n;
  final File file;
}

/// `4 seconds`, `1 minute 20 seconds`, `2 hours`.
String howLong(double seconds) {
  String of(int n, String what) => '$n $what${n == 1 ? '' : 's'}';
  if (seconds > 0 && seconds < 9.95 && seconds != seconds.roundToDouble()) {
    return '${seconds.toStringAsFixed(1)} seconds';
  }
  final s = seconds.round();
  final (h, m, r) = (s ~/ 3600, s % 3600 ~/ 60, s % 60);
  if (h > 0) return m == 0 ? of(h, 'hour') : '${of(h, 'hour')} ${of(m, 'minute')}';
  if (m > 0) return r == 0 ? of(m, 'minute') : '${of(m, 'minute')} ${of(r, 'second')}';
  return of(s, 'second');
}

/// The photos of one film. They are kept on the phone and go to the computer one after the other;
/// when it is away, they wait.
class FilmRoll extends ChangeNotifier {
  FilmRoll(this._core, this.kind, {Future<Directory> Function()? place, this.keepFiles = true})
    : _place = place ?? getTemporaryDirectory;

  final CoreApi _core;

  /// `stop` or `lapse`. Each has its own photos.
  final String kind;

  /// A time-lapse of a whole night would fill the phone, so only its last photo stays.
  final bool keepFiles;
  final Future<Directory> Function() _place;

  String _id = '';
  final _shots = <Shot>[];
  final _waiting = <Shot>[];

  /// Photos whose file is still here.
  final _kept = <int>{};
  int _next = 1;
  bool _sending = false;
  bool _over = false;

  /// How much of the film is made, from 0 to 100. Null when none is being made.
  int? making;

  List<Shot> get shots => List.unmodifiable(_shots);
  int get count => _shots.length;
  int get waiting => _waiting.length;
  double seconds(int fps) => count / fps;

  String get _film => _id.isEmpty ? _id = '$kind${DateTime.now().millisecondsSinceEpoch}' : _id;

  Future<Directory> _dir() async {
    final d = Directory('${(await _place()).path}/yfph_shoot/$_film');
    if (!d.existsSync()) await d.create(recursive: true);
    return d;
  }

  Future<void> add(Uint8List photo) async {
    final n = _next++;
    final f = File('${(await _dir()).path}/$n.jpg');
    await f.writeAsBytes(photo);
    final s = Shot(n, f);
    _kept.add(n);
    _shots.add(s);
    _waiting.add(s);
    _tidy();
    notifyListeners();
    unawaited(_send());
  }

  void _tidy() {
    if (keepFiles) return;
    // The last one is still seen.
    for (final s in _shots.take(_shots.length - 1)) {
      if (_waiting.contains(s) || !_kept.remove(s.n)) continue;
      unawaited(_delete(s));
    }
  }

  void removeAt(int i) {
    final s = _shots.removeAt(i);
    _waiting.remove(s);
    unawaited(_delete(s));
    notifyListeners();
  }

  void removeLast() {
    if (_shots.isNotEmpty) removeAt(_shots.length - 1);
  }

  /// Puts the photo at [from] to the place [to].
  void move(int from, int to) {
    if (to < 0 || to >= _shots.length) return;
    _shots.insert(to, _shots.removeAt(from));
    notifyListeners();
  }

  Future<void> _delete(Shot s) async {
    try {
      await s.file.delete();
    } catch (_) {}
  }

  Future<void> _send() async {
    if (_sending) return;
    _sending = true;
    while (_waiting.isNotEmpty && !_over) {
      final s = _waiting.first;
      try {
        final id = await sendFile(_core, await s.file.readAsBytes());
        await _core.ask(
          'shoot.frame',
          {'film': _film, 'n': s.n, 'file': id},
          '',
          const Duration(seconds: 30),
        );
        _waiting.remove(s);
        _tidy();
        if (!_over) notifyListeners();
      } on AppFailure {
        // The computer is away. The photo is safe here meanwhile.
        await Future<void>.delayed(const Duration(seconds: 3));
      } catch (_) {
        // Taken out while it was on its way.
        _waiting.remove(s);
      }
    }
    _sending = false;
  }

  /// Makes the film on the computer, and starts anew. Answers `{path, name, secs}`.
  Future<Map<String, Object?>> make({required int fps, String name = '', bool keep = false}) async {
    if (_shots.isEmpty) {
      throw const AppFailure(FailureCode.notFound, 'Take some photos first.');
    }
    making = 0;
    notifyListeners();
    final steps = _core.told('shoot.step').where((e) => e.v['film'] == _film).listen((e) {
      making = e.v.num0('done').toInt();
      notifyListeners();
    });
    try {
      final end = DateTime.now().add(const Duration(minutes: 10));
      while (_waiting.isNotEmpty) {
        if (DateTime.now().isAfter(end)) throw AppFailure.fromCode(FailureCode.linkLost);
        await Future<void>.delayed(const Duration(milliseconds: 100));
      }
      final got = await _core.ask(
        'shoot.film',
        {
          'film': _film,
          'order': [for (final s in _shots) s.n],
          'fps': fps,
          'name': name,
          'keep': keep,
        },
        '',
        const Duration(minutes: 30),
      );
      await _forget();
      return got;
    } finally {
      unawaited(steps.cancel());
      making = null;
      if (!_over) notifyListeners();
    }
  }

  Future<void> _forget() async {
    final old = _id.isEmpty ? null : await _dir();
    _shots.clear();
    _waiting.clear();
    _kept.clear();
    _id = '';
    _next = 1;
    try {
      await old?.delete(recursive: true);
    } catch (_) {}
  }

  /// Throws all photos away.
  Future<void> clear() async {
    if (_id.isNotEmpty) _core.hint('shoot.drop', {'film': _film});
    await _forget();
    notifyListeners();
  }

  @override
  void dispose() {
    _over = true;
    super.dispose();
  }
}

/// They stay when the page is left.
final stopMotionProvider = Provider<FilmRoll>((ref) {
  final r = FilmRoll(ref.watch(coreProvider), 'stop');
  ref.onDispose(r.dispose);
  return r;
});

final timeLapseProvider = Provider<FilmRoll>((ref) {
  final r = FilmRoll(ref.watch(coreProvider), 'lapse', keepFiles: false);
  ref.onDispose(r.dispose);
  return r;
});
