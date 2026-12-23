import 'dart:async';

import 'package:yfph/core/models.dart';
import 'package:yfph/core/pad/state.dart';
import 'package:yfph/core/role_driver.dart';
import 'package:yfph/core/rtc_wire.dart';
import 'package:yfph/media/rtc_session.dart';

export 'package:yfph/core/pad/state.dart';

/// The phone as a game controller: the data stream `pad`. Every packet holds the whole controller, so
/// a lost one never leaves a button pressed. Sent at once on a change, and ten times a second
/// besides, which tells the computer that the phone is still there.
class PadSender implements RoleDriver {
  PadSender(RtcWire wire) : _rtc = RtcSender(wire, 'pad');

  final RtcSender _rtc;
  final _rumble = StreamController<(int, int)>.broadcast();

  /// How strongly the game shakes: the small and the large motor, 0 to 255.
  Stream<(int, int)> get rumble => _rumble.stream;

  int _seq = 0;
  PadState _latest = PadState.neutral;
  Timer? _heartbeat;

  @override
  RoleId get role => RoleId.gamepad;

  void update(PadState next) {
    _latest = next.withDeadZone();
    _send();
  }

  /// Takes the controller while this phone is a Bluetooth gamepad.
  void Function(PadState s)? elsewhere;

  void _send() {
    final other = elsewhere;
    if (other != null) return other(_latest);
    _rtc.sendData(_latest.encodePacket(++_seq));
  }

  @override
  Future<void> start(Map<String, Object?> settings) async {
    _latest = PadState.neutral;
    _rtc.onData = (d) {
      if (d.length >= 2) _rumble.add((d[0], d[1]));
    };
    await _rtc.start(data: true);
    _heartbeat?.cancel();
    _heartbeat = Timer.periodic(const Duration(milliseconds: 100), (_) => _send());
  }

  @override
  Future<void> change(Map<String, Object?> settings) async {}

  @override
  Future<void> stop() async {
    _heartbeat?.cancel();
    _heartbeat = null;
    await _rtc.stop();
  }
}
