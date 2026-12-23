import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:path_provider/path_provider.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/lullaby.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/phone_system.dart';
import 'package:yfph/core/role_driver.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/media/camera_sender.dart';
import 'package:yfph/ui/topic.dart';

/// This phone watches a room: its picture and its sound go to the computer, and it can light the
/// room, play a lullaby, and speak with the voice of somebody at another phone.
class WatchSender implements RoleDriver {
  WatchSender(this._core, this.camera, this._system) {
    _said = _core.told('watch.voice').listen((e) => unawaited(_say(e.v)));
  }

  final CoreApi _core;
  final CameraSender camera;
  final PhoneSystem _system;
  final _parts = FileParts();
  late final StreamSubscription<Object?> _said;
  Lullaby? _playing;
  Map<String, Object?> _now = const {};
  Timer? _enough;

  @override
  RoleId get role => RoleId.watch;

  /// A room does not need many pictures a second, and they should not heat the phone all night.
  static Map<String, Object?> _camera(Map<String, Object?> s) => {
    'lens': s['lens'] ?? 'back',
    'res': 720,
    'fps': 15,
    'torch': s['light'] == true,
  };

  @override
  Future<void> start(Map<String, Object?> settings) async {
    _now = Map.of(settings);
    await camera.start(_camera(settings));
    await _sing(settings['lullaby']);
  }

  @override
  Future<void> change(Map<String, Object?> settings) async {
    _now = {..._now, ...settings};
    await camera.change(_camera(_now));
    await _sing(_now['lullaby']);
  }

  Future<File> _file(String name) async =>
      File('${(await getTemporaryDirectory()).path}/yfph_$name');

  Future<void> _sing(Object? name) async {
    final which = Lullaby.of(name);
    if (which == _playing) return;
    _playing = which;
    _enough?.cancel();
    if (which == null) return _system.call<void>('loop');
    final f = await _file('${which.name}.wav');
    if (!f.existsSync()) await f.writeAsBytes(await compute(lullabyWav, which));
    if (_playing != which) return;
    await _system.call<void>('loop', f.path);
    _enough = Timer(const Duration(minutes: 30), () {
      if (_now['lullaby_end'] == false) return;
      final change = ChangeRole(_core.now.me.id, role, const {'lullaby': null});
      unawaited(_core.run(change).catchError((Object _) {}));
    });
  }

  Future<void> _say(Map<String, Object?> part) async {
    final whole = _parts.add(part);
    if (whole == null || camera.picture.value == null) return;
    final f = await _file('voice.m4a');
    await f.writeAsBytes(whole);
    await _system.call<void>('play', {'path': f.path});
  }

  @override
  Future<void> stop() async {
    await _sing(null);
    await camera.stop();
  }

  void dispose() => unawaited(_said.cancel());
}
