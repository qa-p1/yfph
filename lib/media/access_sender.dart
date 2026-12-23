import 'package:yfph/core/models.dart';
import 'package:yfph/core/role_driver.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/media/camera_sender.dart';
import 'package:yfph/media/dictate_sender.dart';

/// Easy control: the face goes to the computer while the head or the eyes are used, and the voice
/// while orders are spoken. With neither, only the big buttons are used, and nothing is sent.
class AccessSender implements RoleDriver {
  AccessSender({required this.camera, required this.voice});

  final CameraSender camera;
  final DictateSender voice;

  static bool usesFace(Map<String, Object?> s) => s.yes('head') || s.yes('eyes');
  static bool usesVoice(Map<String, Object?> s) => s.yes('voice');

  /// Quick enough for a pointer, and small, because only the face matters.
  static const _picture = <String, Object?>{'lens': 'front', 'res': 720, 'fps': 30};

  @override
  RoleId get role => RoleId.access;

  @override
  Future<void> start(Map<String, Object?> settings) async {
    await stop();
    try {
      await change(settings);
    } catch (_) {
      await stop();
      rethrow;
    }
  }

  @override
  Future<void> change(Map<String, Object?> settings) async {
    final face = camera.picture.value != null;
    if (usesFace(settings) != face) {
      await (face ? camera.stop() : camera.start(_picture));
    }
    if (usesVoice(settings) != voice.isOn) {
      await (voice.isOn ? voice.stop() : voice.start(const {}));
    }
  }

  @override
  Future<void> stop() async {
    await camera.stop();
    await voice.stop();
  }
}
