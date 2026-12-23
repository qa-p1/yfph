import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:yfph/core/steady_touch.dart';

/// Lets switches like "Haptics" and "Ignore shaky taps" work everywhere, also in parts of the app
/// that know nothing of them.
class YfphBinding extends WidgetsFlutterBinding {
  /// Whether the phone may tick under the finger.
  static bool haptics = true;

  /// "Ignore shaky taps": every touch is made calm before a page sees it.
  static bool steady = false;
  SteadyTouch _touch = SteadyTouch();

  @override
  void handlePointerEvent(PointerEvent event) {
    if (!steady) {
      _touch = SteadyTouch();
      return super.handlePointerEvent(event);
    }
    if (_touch.calm(event) case final e?) super.handlePointerEvent(e);
  }

  static YfphBinding? _it;

  static void start() => _it ??= YfphBinding();

  @override
  BinaryMessenger createBinaryMessenger() => _Messenger(super.createBinaryMessenger());
}

class _Messenger implements BinaryMessenger {
  _Messenger(this._inner);

  final BinaryMessenger _inner;

  static bool _isTick(String channel, ByteData? message) =>
      channel == SystemChannels.platform.name &&
      SystemChannels.platform.codec.decodeMethodCall(message).method == 'HapticFeedback.vibrate';

  @override
  Future<ByteData?>? send(String channel, ByteData? message) =>
      !YfphBinding.haptics && _isTick(channel, message)
      ? Future.value(SystemChannels.platform.codec.encodeSuccessEnvelope(null))
      : _inner.send(channel, message);

  @override
  void setMessageHandler(String channel, MessageHandler? handler) =>
      _inner.setMessageHandler(channel, handler);

  @override
  // The framework still asks for it.
  // ignore: deprecated_member_use
  Future<void> handlePlatformMessage(
    String channel,
    ByteData? data,
    PlatformMessageResponseCallback? callback,
  ) =>
      // ignore: deprecated_member_use
      _inner.handlePlatformMessage(channel, data, callback);
}
