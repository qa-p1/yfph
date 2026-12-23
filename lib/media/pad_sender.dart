import 'dart:async';
import 'dart:math' as math;
import 'dart:typed_data';

/// Xbox 360 / XInput button bit constants matching `rust/engine/src/gamepad/mod.rs`.
abstract final class PadButtons {
  static const int dpadUp = 0x0001;
  static const int dpadDown = 0x0002;
  static const int dpadLeft = 0x0004;
  static const int dpadRight = 0x0008;
  static const int start = 0x0010;
  static const int back = 0x0020;
  static const int lThumb = 0x0040;
  static const int rThumb = 0x0080;
  static const int lb = 0x0100;
  static const int rb = 0x0200;
  static const int guide = 0x0400;
  static const int a = 0x1000;
  static const int b = 0x2000;
  static const int x = 0x4000;
  static const int y = 0x8000;
}

/// Full controller snapshot matching Rust `PadState`.
class PadState {
  const PadState({
    this.buttons = 0,
    this.lx = 0,
    this.ly = 0,
    this.rx = 0,
    this.ry = 0,
    this.lt = 0,
    this.rt = 0,
  });

  static const neutral = PadState();

  final int buttons;
  final int lx;
  final int ly;
  final int rx;
  final int ry;
  final int lt;
  final int rt;

  /// Applies an 8% radial dead zone to stick inputs.
  PadState withDeadZone([double deadZone = 0.08]) {
    final (nlx, nly) = _radialDeadZone(lx, ly, deadZone);
    final (nrx, nry) = _radialDeadZone(rx, ry, deadZone);
    return PadState(
      buttons: buttons,
      lx: nlx,
      ly: nly,
      rx: nrx,
      ry: nry,
      lt: lt.clamp(0, 255),
      rt: rt.clamp(0, 255),
    );
  }

  /// Encodes `(seq, PadState)` into the 18-byte unordered WebRTC data-channel datagram.
  Uint8List encodePacket(int seq) {
    final data = ByteData(18);
    data.setUint32(0, seq, Endian.little);
    data.setUint32(4, buttons, Endian.little);
    data.setInt16(8, lx.clamp(-32768, 32767), Endian.little);
    data.setInt16(10, ly.clamp(-32768, 32767), Endian.little);
    data.setInt16(12, rx.clamp(-32768, 32767), Endian.little);
    data.setInt16(14, ry.clamp(-32768, 32767), Endian.little);
    data.setUint8(16, lt.clamp(0, 255));
    data.setUint8(17, rt.clamp(0, 255));
    return data.buffer.asUint8List();
  }

  static (int, PadState)? decodePacket(Uint8List bytes) {
    if (bytes.length < 18) return null;
    final data = ByteData.sublistView(bytes);
    return (
      data.getUint32(0, Endian.little),
      PadState(
        buttons: data.getUint32(4, Endian.little),
        lx: data.getInt16(8, Endian.little),
        ly: data.getInt16(10, Endian.little),
        rx: data.getInt16(12, Endian.little),
        ry: data.getInt16(14, Endian.little),
        lt: data.getUint8(16),
        rt: data.getUint8(17),
      ),
    );
  }

  static (int, int) _radialDeadZone(int x, int y, double dz) {
    final nx = x / 32767.0;
    final ny = y / 32767.0;
    final mag = math.sqrt(nx * nx + ny * ny);
    if (mag <= dz) return (0, 0);
    final scaled = ((mag - dz) / (1.0 - dz)).clamp(0.0, 1.0);
    final factor = scaled / mag;
    return (
      (nx * factor * 32767.0).round().clamp(-32767, 32767),
      (ny * factor * 32767.0).round().clamp(-32767, 32767),
    );
  }
}

/// Sends full `PadState` packets over an unordered WebRTC data channel at up to 125 Hz when
/// changing and 10 Hz heartbeat while steady.
class PadSender {
  PadSender({required this.onSendPacket});

  final void Function(Uint8List packet) onSendPacket;
  final _rumble = StreamController<(int, int)>.broadcast();

  Stream<(int, int)> get rumble => _rumble.stream;

  int _seq = 0;
  PadState _latest = PadState.neutral;
  Timer? _heartbeat;

  void update(PadState next) {
    final clean = next.withDeadZone();
    _latest = clean;
    _seq += 1;
    onSendPacket(clean.encodePacket(_seq));
  }

  void startHeartbeat() {
    _heartbeat?.cancel();
    _heartbeat = Timer.periodic(const Duration(milliseconds: 100), (_) {
      _seq += 1;
      onSendPacket(_latest.encodePacket(_seq));
    });
  }

  void onRumble(int small, int large) {
    if (!_rumble.isClosed) {
      _rumble.add((small.clamp(0, 255), large.clamp(0, 255)));
    }
  }

  void dispose() {
    _heartbeat?.cancel();
    _rumble.close();
  }
}
