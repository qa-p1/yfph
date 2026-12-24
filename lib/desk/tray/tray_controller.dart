import 'dart:convert';
import 'dart:io';
import 'dart:math';
import 'dart:ui' show Rect, VoidCallback;

import 'package:yfph/core/store.dart';

/// Persisted desktop window bounds and one-time tray close notice state (S11).
class DeskWindowState {
  const DeskWindowState({
    this.x,
    this.y,
    this.width = 1120,
    this.height = 760,
    this.trayNoticeShown = false,
  });

  final double? x;
  final double? y;
  final double width;
  final double height;
  final bool trayNoticeShown;

  DeskWindowState copyWith({
    double? x,
    double? y,
    double? width,
    double? height,
    bool? trayNoticeShown,
  }) => DeskWindowState(
    x: x ?? this.x,
    y: y ?? this.y,
    width: width ?? this.width,
    height: height ?? this.height,
    trayNoticeShown: trayNoticeShown ?? this.trayNoticeShown,
  );

  Map<String, Object?> toJson() => {
    'x': ?x,
    'y': ?y,
    'width': width,
    'height': height,
    'tray_notice_shown': trayNoticeShown,
  };

  factory DeskWindowState.fromJson(Map<String, Object?> json) => DeskWindowState(
    x: (json['x'] as num?)?.toDouble(),
    y: (json['y'] as num?)?.toDouble(),
    width: (json['width'] as num?)?.toDouble() ?? 1120,
    height: (json['height'] as num?)?.toDouble() ?? 760,
    trayNoticeShown: json['tray_notice_shown'] as bool? ?? false,
  );
}

/// Where the window goes: where it was, if enough of it can be seen on one of [screens], or else the
/// middle of the first. Never larger than its screen. The [screens] are without the bars of the system.
Rect? placeWindow(DeskWindowState was, List<Rect> screens) {
  if (screens.isEmpty) return null;
  final (x, y) = (was.x, was.y);
  Rect? on;
  if (x != null && y != null) {
    on = screens
        .where(
          (a) =>
              x + was.width > a.left + 80 &&
              x < a.right - 80 &&
              y >= a.top - 10 &&
              y < a.bottom - 80,
        )
        .firstOrNull;
  }
  final a = on ?? screens.first;
  final (width, height) = (min(was.width, a.width), min(was.height, a.height));
  if (on != null && width == was.width && height == was.height) {
    return Rect.fromLTWH(x!, y!, width, height);
  }
  return Rect.fromLTWH(
    a.left + (a.width - width) / 2,
    a.top + (a.height - height) / 2,
    width,
    height,
  );
}

/// Manages desktop tray behaviour, single-instance raise-window signalling, and window bounds (S11).
class TrayController {
  TrayController({required Directory dataDir, this.onShowWindow, this.onNotifyTrayOnce})
    : _store = JsonStore(File('${dataDir.path}/window.json')),
      _instanceFile = File('${dataDir.path}/window.instance');

  final JsonStore _store;
  final File _instanceFile;
  final VoidCallback? onShowWindow;
  final VoidCallback? onNotifyTrayOnce;

  DeskWindowState _windowState = const DeskWindowState();
  bool _windowVisible = true;
  ServerSocket? _singleInstanceSocket;

  DeskWindowState get windowState => _windowState;
  bool get windowVisible => _windowVisible;

  Future<void> load() async {
    final json = await _store.read();
    if (json != null) {
      _windowState = DeskWindowState.fromJson(json);
    }
  }

  Future<void> saveBounds({
    double? x,
    double? y,
    required double width,
    required double height,
  }) async {
    _windowState = _windowState.copyWith(x: x, y: y, width: width, height: height);
    await _store.write(_windowState.toJson());
  }

  /// Closing the desktop window hides it to the tray instead of quitting, and shows a one-time notice.
  Future<bool> handleWindowClose() async {
    _windowVisible = false;
    if (!_windowState.trayNoticeShown) {
      _windowState = _windowState.copyWith(trayNoticeShown: true);
      await _store.write(_windowState.toJson());
      onNotifyTrayOnce?.call();
      return true; // Notice was triggered this time.
    }
    return false;
  }

  void showWindow() {
    _windowVisible = true;
    onShowWindow?.call();
  }

  /// Claims single-instance ownership on loopback; returns `true` if this is the primary instance,
  /// or `false` after signalling the first instance to raise its window.
  Future<bool> claimOrRaiseExisting() async {
    if (_instanceFile.existsSync()) {
      try {
        final raw = jsonDecode(_instanceFile.readAsStringSync()) as Map<Object?, Object?>;
        final port = (raw['port'] as num?)?.toInt();
        if (port != null && port > 0) {
          final sock = await Socket.connect(
            InternetAddress.loopbackIPv4,
            port,
            timeout: const Duration(milliseconds: 500),
          );
          sock.write('SHOW\n');
          await sock.flush();
          await sock.close();
          return false;
        }
      } catch (_) {
        // Stale lock file; proceed to bind fresh socket.
      }
    }

    final server = await ServerSocket.bind(InternetAddress.loopbackIPv4, 0);
    _singleInstanceSocket = server;
    await _instanceFile.parent.create(recursive: true);
    await _instanceFile.writeAsString(jsonEncode({'port': server.port, 'pid': pid}));
    server.listen((client) {
      client.listen((bytes) {
        if (utf8.decode(bytes, allowMalformed: true).contains('SHOW')) {
          showWindow();
        }
      });
    });
    return true;
  }

  Future<void> dispose() async {
    await _singleInstanceSocket?.close();
    _singleInstanceSocket = null;
    try {
      if (_instanceFile.existsSync()) _instanceFile.deleteSync();
    } catch (_) {}
  }
}
