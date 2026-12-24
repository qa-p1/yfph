# flutter_webrtc, phones only

A copy of [flutter_webrtc](https://pub.dev/packages/flutter_webrtc) 1.8.0 (MIT, see `LICENSE`) that
builds only on Android and iOS.

On computers yfph sends and receives video in its own engine (`rust/engine`), so the original's
large libwebrtc download for Windows, macOS and Linux would only make the app bigger and the build
slower.

What yfph added is marked with "Added for yfph". When you copy a newer version, bring these along:

- `cameraAbilities` and `cameraControls`: zoom, torch, focus and exposure in one request
  (`CameraControls.java`, `CameraUtils.m`, `camera_utils.dart`);
- `grabGrey`: one small grey picture of a track (`GreyGrabber.java`, `GreyGrabber.m`,
  `camera_utils.dart`).
