import 'dart:async';

import 'package:flutter/services.dart' hide TextInput;
import 'package:yfph/core/models.dart';

/// Connected Bluetooth HID host entry.
class HidLink {
  const HidLink({required this.address, required this.name, required this.connected});
  final String address;
  final String name;
  final bool connected;
}

/// Result of encoding text into US-layout Bluetooth HID keyboard reports.
class HidTextResult {
  const HidTextResult({required this.reports, required this.unmappable});
  final List<Uint8List> reports;
  final List<String> unmappable;
}

/// No-install Bluetooth HID keyboard/mouse/media/gamepad mode (K2, Android 9+).
class BluetoothKeyboard {
  BluetoothKeyboard({MethodChannel? channel})
    : _channel = channel ?? const MethodChannel('io.github.qap1.yfph/hid');

  final MethodChannel _channel;
  final _links = StreamController<HidLink>.broadcast();

  Stream<HidLink> get links => _links.stream;

  /// Plain message shown when an Android OEM disabled the Bluetooth HID Device profile.
  static const oemDisabledMessage = "Your phone's maker turned this off";

  Future<bool> supported() async {
    try {
      final res = await _channel.invokeMethod<bool>('supported');
      return res ?? false;
    } on PlatformException {
      return false;
    } on MissingPluginException {
      return false;
    }
  }

  Future<void> show(String name) async {
    try {
      await _channel.invokeMethod<void>('show', {'name': name});
    } on MissingPluginException {
      // Non-Android / unit test environment.
    }
  }

  /// Sends an [InputEvent] as Bluetooth HID report(s) over the native Android channel.
  void send(InputEvent e) {
    final reports = encodeInputEvent(e);
    for (final r in reports) {
      unawaited(
        _channel.invokeMethod<void>('sendReport', {'id': r.$1, 'data': r.$2}).catchError((_) {}),
      );
    }
  }

  void dispose() {
    _links.close();
  }

  /// Encodes one keyboard HID report (8 bytes: `[mods, 0, key1..key6]`, Report ID 1).
  static Uint8List encodeKeyReport({int modifiers = 0, int usage = 0}) =>
      Uint8List.fromList([modifiers & 0xFF, 0x00, usage & 0xFF, 0, 0, 0, 0, 0]);

  /// Encodes one mouse HID report (4 bytes: `[buttons, dx, dy, wheel]`, Report ID 2).
  static Uint8List encodeMouseReport({int buttons = 0, int dx = 0, int dy = 0, int wheel = 0}) =>
      Uint8List.fromList([
        buttons & 0x07,
        dx.clamp(-127, 127) & 0xFF,
        dy.clamp(-127, 127) & 0xFF,
        wheel.clamp(-127, 127) & 0xFF,
      ]);

  /// Encodes one Consumer Control (media) HID report (2 bytes little-endian, Report ID 3).
  static Uint8List encodeMediaReport(MediaKey key) {
    final usage = switch (key) {
      MediaKey.play => 0x00CD,
      MediaKey.next => 0x00B5,
      MediaKey.prev => 0x00B6,
      MediaKey.up => 0x00E9,
      MediaKey.down => 0x00EA,
      MediaKey.mute => 0x00E2,
    };
    return Uint8List.fromList([usage & 0xFF, (usage >> 8) & 0xFF]);
  }

  /// Encodes a Shift+Tab combo report (Left Shift `0x02`, Tab `0x2B`).
  static Uint8List encodeCombo({required int modifiers, required int usage}) =>
      encodeKeyReport(modifiers: modifiers, usage: usage);

  /// Encodes a string into US-QWERTY press+release HID keyboard reports, collecting any
  /// characters outside the US layout so the screen can tell the person which ones cannot be typed.
  static HidTextResult encodeTextReports(String text) {
    final reports = <Uint8List>[];
    final unmappable = <String>[];
    for (final rune in text.runes) {
      final ch = String.fromCharCode(rune);
      final mapped = _usCharMap[ch];
      if (mapped == null) {
        if (!unmappable.contains(ch)) unmappable.add(ch);
        continue;
      }
      reports.add(encodeKeyReport(modifiers: mapped.$1, usage: mapped.$2));
      reports.add(encodeKeyReport()); // release
    }
    return HidTextResult(reports: reports, unmappable: unmappable);
  }

  /// Converts a yfph [InputEvent] into `(reportId, payload)` pairs.
  static List<(int, Uint8List)> encodeInputEvent(InputEvent e) {
    return switch (e) {
      MoveInput(:final dx, :final dy) => [(2, encodeMouseReport(dx: dx.round(), dy: dy.round()))],
      ScrollInput(:final dy) => [(2, encodeMouseReport(wheel: (-dy).round()))],
      ButtonInput(:final button, :final down) => [
        (
          2,
          encodeMouseReport(
            buttons: down
                ? switch (button) {
                    MouseButton.left => 0x01,
                    MouseButton.right => 0x02,
                    MouseButton.middle => 0x04,
                  }
                : 0,
          ),
        ),
      ],
      KeyInput(:final code, :final down) => [(1, encodeKeyReport(usage: down ? code : 0))],
      MediaInput(:final k) => [
        (3, encodeMediaReport(k)),
        (3, Uint8List.fromList([0, 0])),
      ],
      TextInput(:final s) => [for (final r in encodeTextReports(s).reports) (1, r)],
      _ => const [],
    };
  }

  static const _shift = 0x02;
  static const Map<String, (int, int)> _usCharMap = {
    'a': (0, 0x04),
    'b': (0, 0x05),
    'c': (0, 0x06),
    'd': (0, 0x07),
    'e': (0, 0x08),
    'f': (0, 0x09),
    'g': (0, 0x0A),
    'h': (0, 0x0B),
    'i': (0, 0x0C),
    'j': (0, 0x0D),
    'k': (0, 0x0E),
    'l': (0, 0x0F),
    'm': (0, 0x10),
    'n': (0, 0x11),
    'o': (0, 0x12),
    'p': (0, 0x13),
    'q': (0, 0x14),
    'r': (0, 0x15),
    's': (0, 0x16),
    't': (0, 0x17),
    'u': (0, 0x18),
    'v': (0, 0x19),
    'w': (0, 0x1A),
    'x': (0, 0x1B),
    'y': (0, 0x1C),
    'z': (0, 0x1D),
    'A': (_shift, 0x04),
    'B': (_shift, 0x05),
    'C': (_shift, 0x06),
    'D': (_shift, 0x07),
    'E': (_shift, 0x08),
    'F': (_shift, 0x09),
    'G': (_shift, 0x0A),
    'H': (_shift, 0x0B),
    'I': (_shift, 0x0C),
    'J': (_shift, 0x0D),
    'K': (_shift, 0x0E),
    'L': (_shift, 0x0F),
    'M': (_shift, 0x10),
    'N': (_shift, 0x11),
    'O': (_shift, 0x12),
    'P': (_shift, 0x13),
    'Q': (_shift, 0x14),
    'R': (_shift, 0x15),
    'S': (_shift, 0x16),
    'T': (_shift, 0x17),
    'U': (_shift, 0x18),
    'V': (_shift, 0x19),
    'W': (_shift, 0x1A),
    'X': (_shift, 0x1B),
    'Y': (_shift, 0x1C),
    'Z': (_shift, 0x1D),
    '1': (0, 0x1E),
    '2': (0, 0x1F),
    '3': (0, 0x20),
    '4': (0, 0x21),
    '5': (0, 0x22),
    '6': (0, 0x23),
    '7': (0, 0x24),
    '8': (0, 0x25),
    '9': (0, 0x26),
    '0': (0, 0x27),
    '\n': (0, 0x28),
    '\t': (0, 0x2B),
    ' ': (0, 0x2C),
    '-': (0, 0x2D),
    '=': (0, 0x2E),
    '[': (0, 0x2F),
    ']': (0, 0x30),
    r'\': (0, 0x31),
    ';': (0, 0x33),
    "'": (0, 0x34),
    '`': (0, 0x35),
    ',': (0, 0x36),
    '.': (0, 0x37),
    '/': (0, 0x38),
    '!': (_shift, 0x1E),
    '@': (_shift, 0x1F),
    '#': (_shift, 0x20),
    r'$': (_shift, 0x21),
    '%': (_shift, 0x22),
    '^': (_shift, 0x23),
    '&': (_shift, 0x24),
    '*': (_shift, 0x25),
    '(': (_shift, 0x26),
    ')': (_shift, 0x27),
    '_': (_shift, 0x2D),
    '+': (_shift, 0x2E),
    '{': (_shift, 0x2F),
    '}': (_shift, 0x30),
    '|': (_shift, 0x31),
    ':': (_shift, 0x33),
    '"': (_shift, 0x34),
    '~': (_shift, 0x35),
    '<': (_shift, 0x36),
    '>': (_shift, 0x37),
    '?': (_shift, 0x38),
  };
}
