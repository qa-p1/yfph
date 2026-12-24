import 'package:yfph/core/models.dart';

/// The way `rtc.*` messages travel between this phone and the computer that uses it.
abstract interface class RtcWire {
  void sendSignal(WireMessage signal);
  Stream<WireMessage> get signals;
}
