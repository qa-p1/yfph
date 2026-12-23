import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:launch_at_startup/launch_at_startup.dart';
import 'package:nativeapi/nativeapi.dart' as native;
import 'package:tray_manager/tray_manager.dart' as t;
import 'package:window_manager/window_manager.dart' as w;
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/log.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/desk/tray/tray_controller.dart';
import 'package:yfph/desk/tray/tray_menu.dart';

/// The window of this computer. Null on phones and in tests.
final deskWindowProvider = Provider<DeskWindow?>((_) => null);

/// The window, the tray icon with its menu and panel, and starting with the computer.
class DeskWindow {
  DeskWindow(this.dir) {
    _memory = TrayController(dataDir: dir, onShowWindow: show, onNotifyTrayOnce: _sayOnce);
  }

  final Directory dir;
  late final TrayController _memory;
  late CoreApi _core;

  /// Started by the system at sign in: only the tray.
  static const hiddenFlag = '--hidden';

  w.Window? _window;
  t.TrayIcon? _icon;

  /// What the system shows must not be collected while it is shown.
  final _held = <Object>[];
  String _sign = '';
  bool? _live;
  Timer? _save;
  bool _quitting = false;

  /// The window is small and stands at the tray icon.
  final ValueNotifier<bool> panel = ValueNotifier(false);

  /// A page that somebody chose outside of the window.
  final pages = StreamController<String>.broadcast();

  /// False when yfph runs already. Its window has come to the front then.
  Future<bool> claim() => _memory.claimOrRaiseExisting();

  Future<void> start(CoreApi core, {required bool hidden}) async {
    _core = core;
    await _memory.load();
    _window =
        w.WindowManager.instance.getCurrent() ?? w.WindowManager.instance.getAll().firstOrNull;
    final win = _window;
    if (win != null) {
      _place(win);
      win.addListener(_onWindow);
      _limit();
    }
    _drawTray(core.now);
    core.states.listen(_drawTray);
    if (!Platform.isWindows) {
      for (final s in [ProcessSignal.sigterm, ProcessSignal.sigint]) {
        s.watch().listen((_) => unawaited(quit()));
      }
    }
    // A window that hides with no icon could never be opened again.
    if (hidden) _icon == null ? show() : win?.hide();
  }

  /// The least size, once it can be seen: on Linux a window that is not there yet grows by it.
  void _limit([int tries = 50]) {
    final win = _window;
    if (win == null || panel.value) return;
    if (win.isVisible) {
      // Its frame is known only now.
      if (!_placed) _place(win);
      _placed = true;
      win.minimumSize = _least;
    } else if (tries > 0) {
      Timer(const Duration(milliseconds: 100), () => _limit(tries - 1));
    }
  }

  bool _placed = false;
  static const _least = native.Size(width: 720, height: 520);

  /// Whether somebody can see it now.
  bool get seen => (_window?.isVisible ?? true) && !(_window?.isMinimized ?? false);

  void _onWindow(w.WindowEvent e) {
    switch (e) {
      case w.WindowCloseRequestedEvent():
        e.request.cancel();
        unawaited(_close());
      case w.WindowMovedEvent() || w.WindowResizedEvent():
        if (panel.value || !_placed) return;
        _save?.cancel();
        _save = Timer(const Duration(milliseconds: 500), _remember);
      case w.WindowBlurredEvent():
        if (panel.value) _leavePanel(hide: true);
      default:
    }
  }

  Future<void> _close() async {
    if (_icon == null || _core.now.settings['keep_in_tray'] == false) return quit();
    _window?.hide();
    await _memory.handleWindowClose();
  }

  void _sayOnce() => _core.hint('notify', {
    'title': 'yfph keeps running',
    'text': 'Your phone stays connected. Open or quit yfph with its icon in the tray.',
  });

  void _remember() {
    final win = _window;
    if (win == null || panel.value || !seen || win.isMaximized || win.isFullScreen) return;
    final b = win.bounds;
    unawaited(_memory.saveBounds(x: b.x, y: b.y, width: b.width, height: b.height));
  }

  /// Where it was, if a screen is still there.
  void _place(w.Window win) {
    final s = _memory.windowState;
    final (x, y) = (s.x, s.y);
    if (x == null || y == null) {
      win
        ..setSize(native.Size(width: s.width, height: s.height), false)
        ..center();
      return;
    }
    final fits = native.DisplayManager.instance.getAll().any((d) {
      final a = d.workArea;
      return x + s.width > a.x + 80 &&
          x < a.x + a.width - 80 &&
          y >= a.y - 10 &&
          y < a.y + a.height - 80;
    });
    if (fits) {
      win.bounds = native.Rectangle(x: x, y: y, width: s.width, height: s.height);
    } else {
      win
        ..setSize(native.Size(width: s.width, height: s.height), false)
        ..center();
    }
  }

  /// Brings the whole window to the front.
  void show([String? page]) {
    final win = _window;
    if (win == null) return;
    if (panel.value) _leavePanel(hide: false);
    if (win.isMinimized) win.restore();
    win
      ..show()
      ..focus();
    _limit();
    if (page != null) pages.add(page);
  }

  void _openPanel() {
    final win = _window;
    final icon = _icon?.getBounds();
    if (win == null || (seen && !panel.value) || icon == null || icon.width <= 0) return show();
    if (panel.value) return _leavePanel(hide: true);
    const width = 360.0, height = 640.0;
    final (cx, cy) = (icon.x + icon.width / 2, icon.y + icon.height / 2);
    final screens = native.DisplayManager.instance.getAll();
    final on =
        screens.where((d) {
          final (o, s) = (d.position, d.size);
          return cx >= o.x && cx < o.x + s.width && cy >= o.y && cy < o.y + s.height;
        }).firstOrNull ??
        screens.firstOrNull;
    if (on == null) return show();
    final a = on.workArea;
    final high = height.clamp(320.0, a.height - 16);
    // The menu bar of a Mac is at the top, the bar of Windows mostly at the bottom.
    final top = cy < on.position.y + on.size.height / 2;
    panel.value = true;
    win
      ..minimumSize = const native.Size(width: 320, height: 320)
      ..titleBarStyle = w.TitleBarStyle.hidden
      ..isWindowControlButtonsVisible = false
      ..isResizable = false
      ..isAlwaysOnTop = true
      ..isVisibleInTaskbar = false
      ..bounds = native.Rectangle(
        x: (cx - width / 2).clamp(a.x + 8, a.x + a.width - width - 8),
        y: top ? a.y + 8 : a.y + a.height - high - 8,
        width: width,
        height: high,
      )
      ..show()
      ..focus();
  }

  void _leavePanel({required bool hide}) {
    final win = _window;
    if (win == null) return;
    if (hide) win.hide();
    win
      ..isAlwaysOnTop = false
      ..isResizable = true
      ..isVisibleInTaskbar = true
      ..isWindowControlButtonsVisible = true
      ..titleBarStyle = w.TitleBarStyle.normal
      ..minimumSize = const native.Size(width: 0, height: 0);
    _place(win);
    panel.value = false;
    if (!hide) _limit();
  }

  /// Ends yfph and everything that it does.
  Future<void> quit() async {
    if (_quitting) return;
    _quitting = true;
    try {
      await _core.run(const Quit()).timeout(const Duration(seconds: 2));
    } on Object catch (e) {
      YfLog.warn('window', 'quit: $e');
    }
    _icon?.setVisible(false);
    _icon?.dispose();
    await _memory.dispose();
    exit(0);
  }

  void _drawTray(CoreState s) {
    if (_quitting) return;
    try {
      if (!t.TrayManager.instance.isSupported()) return;
      final fresh = _icon == null;
      final icon = _icon ??= t.TrayIcon.create();
      if (icon == null) return;
      if (_live != s.anyRoleLive) {
        _live = s.anyRoleLive;
        final name = s.anyRoleLive ? 'tray_live' : 'tray_idle';
        icon
          ..icon = t.ImageAsset.fromAsset(
            Platform.isWindows
                ? 'assets/icon/$name.ico'
                : Platform.isMacOS
                ? 'assets/icon/tray_mac.png'
                : 'assets/icon/$name.png',
          )
          ..isIconTemplate = Platform.isMacOS
          ..setTooltip(s.anyRoleLive ? 'yfph is in use' : 'yfph');
        // The menu bar has one colour, so a dot says it there.
        if (Platform.isMacOS) icon.setTitle(s.anyRoleLive ? '•' : null);
      }
      final lines = trayMenu(s);
      final sign = lines.map((l) => l.sign).join('\n');
      if (sign != _sign) {
        _sign = sign;
        final held = <Object>[];
        final menu = _menuOf(lines, held);
        if (menu == null) return;
        icon
          ..setContextMenu(menu)
          ..setContextMenuTrigger(t.ContextMenuTrigger.rightClicked);
        // The old one may still be open under somebody's finger.
        final old = [..._held];
        _held
          ..clear()
          ..addAll(held);
        Timer(const Duration(minutes: 1), old.clear);
      }
      if (fresh) {
        icon
          ..addListener((e) {
            if (e is t.TrayIconClickedEvent) Platform.isLinux ? show() : _openPanel();
          })
          ..setVisible(true);
      }
    } on Object catch (e) {
      YfLog.warn('window', 'no tray here: $e');
      _icon = null;
    }
  }

  t.Menu? _menuOf(List<TrayLine> lines, List<Object> held) {
    final menu = t.Menu.create();
    if (menu == null) return null;
    held.add(menu);
    for (final l in lines) {
      if (l.label.isEmpty) {
        menu.addSeparator();
        continue;
      }
      final item = t.MenuItem.createWithLabelAndType(
        l.label,
        l.more.isNotEmpty
            ? t.MenuItemType.submenu
            : l.on != null
            ? t.MenuItemType.checkbox
            : t.MenuItemType.normal,
      );
      if (item == null) continue;
      held.add(item);
      if (l.on != null) {
        item.state = l.on! ? t.MenuItemState.checked : t.MenuItemState.unchecked;
      }
      if (l.more.isNotEmpty) item.submenu = _menuOf(l.more, held);
      item
        ..isEnabled = l.act != null || l.more.isNotEmpty
        ..addListener((e) {
          if (e is! t.MenuItemClickedEvent) return;
          switch (l.act) {
            case TrayRun(:final command):
              _core.run(command).ignore();
            case TrayOpen():
              show();
            case TrayQuit():
              unawaited(quit());
            case null:
          }
        });
      menu.addItem(item);
    }
    return menu;
  }

  static LaunchAtLogin? _login() {
    if (!LaunchAtLogin.isSupported()) return null;
    final l = LaunchAtLogin.createWithIdAndDisplayName('io.github.qap1.yfph', 'yfph');
    // An AppImage runs from a folder that is gone after it quits.
    final program = Platform.environment['APPIMAGE'] ?? Platform.resolvedExecutable;
    if (!Platform.isMacOS) l?.setProgram(program, const [hiddenFlag]);
    return l;
  }

  /// Null where the system has no such thing.
  bool? get startsWithComputer {
    try {
      return _login()?.isEnabled;
    } on Object catch (e) {
      YfLog.warn('window', 'login: $e');
      return null;
    }
  }

  /// False when the system said no.
  bool startWithComputer(bool on) {
    try {
      final l = _login();
      if (l == null) return false;
      return on ? l.enable() : l.disable();
    } on Object catch (e) {
      YfLog.warn('window', 'login: $e');
      return false;
    }
  }
}
