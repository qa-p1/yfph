import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart' hide TextInput;
import 'package:yfph/core/models.dart';
import 'package:yfph/core/pad/state.dart';
import 'package:yfph/core/phone_system.dart';

/// A computer, TV or tablet that was paired with this phone.
@immutable
class HidLink {
  const HidLink({
    required this.address,
    required this.name,
    this.connected = false,
    this.tv = false,
  });

  final String address;
  final String name;
  final bool connected;
  final bool tv;
}

/// Whether this phone can be a Bluetooth keyboard, and whether it is one now.
enum HidState { off, starting, on, bluetoothOff, denied, old, byMaker }

/// Result of encoding text into US-layout Bluetooth HID keyboard reports.
class HidTextResult {
  const HidTextResult({required this.reports, required this.unmappable});
  final List<Uint8List> reports;
  final List<String> unmappable;
}

/// The phone as a normal Bluetooth keyboard, mouse and gamepad (Android 9 and newer). While another
/// device uses it, everything that would go to the computer goes there.
class BluetoothKeyboard extends ChangeNotifier {
  BluetoothKeyboard({MethodChannel? channel, PhoneSystem? system})
    : _channel = channel ?? const MethodChannel('io.github.qap1.yfph/hid'),
      _system = system ?? PhoneSystem.instance;

  static final BluetoothKeyboard instance = BluetoothKeyboard();

  final MethodChannel _channel;
  final PhoneSystem _system;
  StreamSubscription<Object?>? _sub;

  HidState _state = HidState.off;
  HidState get state => _state;

  List<HidLink> _links = const [];
  List<HidLink> get links => _links;

  /// The one that this phone types on now.
  HidLink? get inUse => _links.where((l) => l.connected).firstOrNull;

  /// Letters that a keyboard of this kind does not have, from the last text.
  final ValueNotifier<List<String>> notTyped = ValueNotifier(const []);

  Future<T?> _call<T>(String method, [Object? args]) async {
    try {
      return await _channel.invokeMethod<T>(method, args);
    } on MissingPluginException {
      return null;
    } on PlatformException {
      return null;
    }
  }

  void _set(HidState s) {
    _state = s;
    notifyListeners();
  }

  Future<void> show([String name = 'yfph keyboard']) async {
    if (_state == HidState.starting) return;
    _sub ??= _system.on('hid').listen((v) => _take(v is List ? v : const []));
    _set(HidState.starting);
    final got = await _call<String>('show', {'name': name});
    _set(switch (got) {
      'on' => HidState.on,
      'bluetooth_off' => HidState.bluetoothOff,
      'denied' => HidState.denied,
      'old' || null => HidState.old,
      _ => HidState.byMaker,
    });
    if (_state == HidState.on) await refresh();
  }

  Future<void> refresh() async => _take(await _call<List<Object?>>('hosts') ?? const []);

  void _take(List<Object?> all) {
    _links = [
      for (final h in all)
        if (h is Map)
          HidLink(
            address: '${h['address']}',
            name: '${h['name']}',
            connected: h['on'] == true,
            tv: h['tv'] == true,
          ),
    ];
    _held.clear();
    notifyListeners();
  }

  /// Lets others find this phone for five minutes. Android asks first.
  Future<void> visible() async => _call<void>('visible');

  Future<bool> connect(HidLink to) async => await _call<bool>('connect', to.address) ?? false;

  Future<void> hide() async {
    await _call<void>('hide');
    _links = const [];
    _set(HidState.off);
  }

  final _held = HidReports();

  void _send((int, Uint8List) r) =>
      unawaited(_call<bool>('sendReport', {'id': r.$1, 'data': r.$2}));

  void send(InputEvent e) {
    if (e case TextInput(:final s)) {
      final missing = encodeTextReports(s).unmappable;
      if (missing.isNotEmpty) notTyped.value = missing;
    }
    _held.of(e).forEach(_send);
  }

  void sendPad(PadState s) => _send((4, encodePad(s)));

  /// Encodes one keyboard HID report (8 bytes: `[mods, 0, key1..key6]`, Report ID 1).
  static Uint8List encodeKeys({int modifiers = 0, List<int> keys = const []}) => Uint8List(8)
    ..[0] = modifiers & 0xFF
    ..setRange(2, 2 + keys.length.clamp(0, 6), keys);

  static Uint8List encodeKeyReport({int modifiers = 0, int usage = 0}) =>
      encodeKeys(modifiers: modifiers, keys: [if (usage != 0) usage]);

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

  /// Encodes a gamepad (9 bytes, Report ID 4): 16 buttons in the order Linux, Android and browsers
  /// expect, the cross, both sticks and both triggers.
  static Uint8List encodePad(PadState s) {
    const order = [
      PadButtons.a,
      PadButtons.b,
      0,
      PadButtons.x,
      PadButtons.y,
      0,
      PadButtons.lb,
      PadButtons.rb,
      0,
      0,
      PadButtons.back,
      PadButtons.start,
      PadButtons.guide,
      PadButtons.lThumb,
      PadButtons.rThumb,
      0,
    ];
    var bits = 0;
    for (var i = 0; i < order.length; i++) {
      if (s.buttons & order[i] != 0) bits |= 1 << i;
    }
    bool on(int b) => s.buttons & b != 0;
    final x = (on(PadButtons.dpadRight) ? 1 : 0) - (on(PadButtons.dpadLeft) ? 1 : 0);
    final y = (on(PadButtons.dpadDown) ? 1 : 0) - (on(PadButtons.dpadUp) ? 1 : 0);
    // 1 is up, and then around with the clock. 0 is nothing.
    final hat = switch ((x, y)) {
      (0, -1) => 1,
      (1, -1) => 2,
      (1, 0) => 3,
      (1, 1) => 4,
      (0, 1) => 5,
      (-1, 1) => 6,
      (-1, 0) => 7,
      (-1, -1) => 8,
      _ => 0,
    };
    int stick(int v) => ((v + 32768) >> 8).clamp(0, 255);
    return Uint8List.fromList([
      bits & 0xFF,
      bits >> 8,
      hat,
      stick(s.lx),
      // Up is less on a gamepad, and more here.
      255 - stick(s.ly),
      stick(s.rx),
      255 - stick(s.ry),
      s.lt.clamp(0, 255),
      s.rt.clamp(0, 255),
    ]);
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

/// Turns single events into whole reports. A report says everything that is held, so this keeps it:
/// a drag is a move with the button still in it.
class HidReports {
  int _buttons = 0;
  int _mods = 0;
  final _keys = <int>[];
  double _x = 0, _y = 0, _wheel = 0;

  void clear() {
    _buttons = 0;
    _mods = 0;
    _keys.clear();
    _x = _y = _wheel = 0;
  }

  static int _mod(int code) => code >= 0xE0 && code <= 0xE7 ? 1 << (code - 0xE0) : 0;

  (int, Uint8List) get _keyboard =>
      (1, BluetoothKeyboard.encodeKeys(modifiers: _mods, keys: _keys));

  List<(int, Uint8List)> of(InputEvent e) => switch (e) {
    MoveInput(:final dx, :final dy) => _move(dx, dy),
    ScrollInput(:final dy) => _scroll(-dy),
    ZoomInput(:final d) => [
      (1, BluetoothKeyboard.encodeKeys(modifiers: _mods | 1, keys: _keys)),
      (2, BluetoothKeyboard.encodeMouseReport(buttons: _buttons, wheel: d > 0 ? 1 : -1)),
      _keyboard,
    ],
    ButtonInput(:final button, :final down) => [_button(button, down)],
    KeyInput(:final code, :final down) => [_key(code, down)],
    ComboInput(:final codes) => _combo(codes),
    MediaInput(:final k) => [(3, BluetoothKeyboard.encodeMediaReport(k)), (3, Uint8List(2))],
    TextInput(:final s, :final back) => [
      for (var i = 0; i < back; i++) ...[
        (1, BluetoothKeyboard.encodeKeyReport(usage: 0x2A)),
        (1, BluetoothKeyboard.encodeKeyReport()),
      ],
      for (final r in BluetoothKeyboard.encodeTextReports(s).reports) (1, r),
    ],
    PointInput() || PenInput() => const [],
  };

  /// One report holds 127 points at most, and only whole ones: what is left goes with the next.
  List<(int, Uint8List)> _move(double dx, double dy) {
    _x += dx;
    _y += dy;
    final out = <(int, Uint8List)>[];
    while (out.length < 8) {
      final x = _x.truncate().clamp(-127, 127);
      final y = _y.truncate().clamp(-127, 127);
      if (x == 0 && y == 0) break;
      _x -= x;
      _y -= y;
      out.add((2, BluetoothKeyboard.encodeMouseReport(buttons: _buttons, dx: x, dy: y)));
    }
    return out;
  }

  List<(int, Uint8List)> _scroll(double notches) {
    _wheel += notches;
    final w = _wheel.truncate();
    if (w == 0) return const [];
    _wheel -= w;
    return [(2, BluetoothKeyboard.encodeMouseReport(buttons: _buttons, wheel: w))];
  }

  (int, Uint8List) _button(MouseButton b, bool down) {
    final bit = switch (b) {
      MouseButton.left => 1,
      MouseButton.right => 2,
      MouseButton.middle => 4,
    };
    _buttons = down ? _buttons | bit : _buttons & ~bit;
    return (2, BluetoothKeyboard.encodeMouseReport(buttons: _buttons));
  }

  (int, Uint8List) _key(int code, bool down) {
    final mod = _mod(code);
    if (mod != 0) {
      _mods = down ? _mods | mod : _mods & ~mod;
    } else {
      _keys.remove(code);
      if (down) _keys.add(code);
    }
    return _keyboard;
  }

  List<(int, Uint8List)> _combo(List<int> codes) {
    final mods = codes.fold(_mods, (m, c) => m | _mod(c));
    return [
      (
        1,
        BluetoothKeyboard.encodeKeys(
          modifiers: mods,
          keys: [
            for (final c in codes)
              if (_mod(c) == 0) c,
          ],
        ),
      ),
      _keyboard,
    ];
  }
}
