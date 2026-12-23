import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

/// Lets the "Haptics" switch work everywhere, also in parts of the app that know nothing of it.
class YfphBinding extends WidgetsFlutterBinding {
  /// Whether the phone may tick under the finger.
  static bool haptics = true;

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
