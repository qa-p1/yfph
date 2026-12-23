# flutter_webrtc, phones only

A copy of [flutter_webrtc](https://pub.dev/packages/flutter_webrtc) 1.8.0 (MIT, see `LICENSE`) that
builds only on Android and iOS.

On computers yfph sends and receives video in its own engine (`rust/engine`), so the original's
large libwebrtc download for Windows, macOS and Linux would only make the app bigger and the build
slower. Nothing in the code is changed; to update, copy `lib`, `android` and `ios` of a newer version.
