import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';

/// Keys that phones do not have, by their USB numbers.
abstract final class Hid {
  static const enter = 0x28;
  static const escape = 0x29;
  static const backspace = 0x2A;
  static const tab = 0x2B;
  static const space = 0x2C;
  static const delete = 0x4C;
  static const right = 0x4F;
  static const left = 0x50;
  static const down = 0x51;
  static const up = 0x52;
  static const ctrl = 0xE0;
  static const shift = 0xE1;
  static const alt = 0xE2;
  static const win = 0xE3;

  /// The key of a letter or digit, or null.
  static int? of(String ch) {
    final c = ch.toLowerCase();
    if (c.length != 1) return null;
    final n = c.codeUnitAt(0);
    if (n >= 0x61 && n <= 0x7A) return 0x04 + n - 0x61;
    if (n >= 0x31 && n <= 0x39) return 0x1E + n - 0x31;
    return switch (c) {
      '0' => 0x27,
      ' ' => space,
      '-' => 0x2D,
      '=' => 0x2E,
      ',' => 0x36,
      '.' => 0x37,
      '/' => 0x38,
      _ => null,
    };
  }

  /// The key most shortcuts use: Command on a Mac, Control elsewhere.
  static int main(DeviceKind? kind) => kind == DeviceKind.macos ? win : ctrl;
}

extension Press on CoreApi {
  void press(int code) {
    input(KeyInput(code, down: true));
    input(KeyInput(code, down: false));
  }
}
