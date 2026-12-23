import 'package:yfph/core/models.dart';
import 'package:yfph/core/role_driver.dart';
import 'package:yfph/media/camera_sender.dart';
import 'package:yfph/media/screen_player.dart';

/// The face goes to the computer, and what the computer drew in its place comes back.
class AvatarSender implements RoleDriver {
  AvatarSender({required this.camera, required this.mask});

  final CameraSender camera;
  final ScreenPlayer mask;

  /// Enough to see fingers, and small enough to follow quickly.
  static const _picture = <String, Object?>{'lens': 'front', 'res': 720, 'fps': 30};

  @override
  RoleId get role => RoleId.avatar;

  @override
  Future<void> start(Map<String, Object?> settings) async {
    await mask.start(const {});
    try {
      await camera.start({..._picture, 'lens': ?settings['lens']});
    } catch (_) {
      await stop();
      rethrow;
    }
  }

  @override
  Future<void> change(Map<String, Object?> settings) async {
    if (settings.containsKey('lens')) await camera.change({'lens': settings['lens']});
  }

  @override
  Future<void> stop() async {
    await camera.stop();
    await mask.stop();
  }
}
