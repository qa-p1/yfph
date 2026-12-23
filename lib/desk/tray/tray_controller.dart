import 'dart:convert';
import 'dart:io';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/store.dart';

/// Persisted desktop window bounds and one-time tray close notice state (S11).
class DeskWindowState {
  const DeskWindowState({
    this.x,
    this.y,
    this.width = 1120,
    this.height = 760,
    this.startWithComputer = false,
    this.trayNoticeShown = false,
  });

  final double? x;
  final double? y;
  final double width;
  final double height;
  final bool startWithComputer;
  final bool trayNoticeShown;

  DeskWindowState copyWith({
    double? x,
    double? y,
    double? width,
    double? height,
    bool? startWithComputer,
    bool? trayNoticeShown,
  }) => DeskWindowState(
    x: x ?? this.x,
    y: y ?? this.y,
    width: width ?? this.width,
    height: height ?? this.height,
    startWithComputer: startWithComputer ?? this.startWithComputer,
    trayNoticeShown: trayNoticeShown ?? this.trayNoticeShown,
  );

  Map<String, Object?> toJson() => {
    'x': ?x,
    'y': ?y,
    'width': width,
    'height': height,
    'start_with_computer': startWithComputer,
    'tray_notice_shown': trayNoticeShown,
  };

  factory DeskWindowState.fromJson(Map<String, Object?> json) => DeskWindowState(
    x: (json['x'] as num?)?.toDouble(),
    y: (json['y'] as num?)?.toDouble(),
    width: (json['width'] as num?)?.toDouble() ?? 1120,
    height: (json['height'] as num?)?.toDouble() ?? 760,
    startWithComputer: json['start_with_computer'] as bool? ?? false,
    trayNoticeShown: json['tray_notice_shown'] as bool? ?? false,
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

  Future<void> setStartWithComputer(bool enabled) async {
    _windowState = _windowState.copyWith(startWithComputer: enabled);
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

/// Tray popup panel matching `Tray.png` (live toggles, quick presets, volume, phones, Stop all).
class TrayPopup extends ConsumerWidget {
  const TrayPopup({super.key, this.onOpenSettings});

  final VoidCallback? onOpenSettings;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final core = ref.watch(coreProvider);
    final state = ref.watch(stateProvider).value ?? core.now;
    final p = context.yf;

    final phones = state.devices.where((d) => d.kind.isPhone).toList();
    final primaryPhone = phones.firstOrNull;
    final primaryId = primaryPhone?.id ?? state.me.id;
    final roles = state.roles[primaryId] ?? const <RoleId, RoleStatus>{};
    final mic = roles[RoleId.mic];
    final cam = roles[RoleId.camera];
    final micOn = mic?.run == RoleRun.on && (mic?.settings['muted'] as bool? ?? false) == false;
    final camOn = cam?.run == RoleRun.on;
    final vol = ((state.computer?.volume ?? 0.64) * 100).round();

    return Scaffold(
      backgroundColor: p.bg,
      body: SafeArea(
        child: SingleChildScrollView(
          padding: const EdgeInsets.all(YfSpace.l),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            spacing: YfSpace.m,
            children: [
              Row(
                mainAxisAlignment: MainAxisAlignment.spaceBetween,
                children: [
                  const YfWordmark('yfph'),
                  YfIconButton(
                    icon: Ph.gearSix,
                    label: 'Open settings',
                    onTap: onOpenSettings ?? () {},
                  ),
                ],
              ),
              YfCard.rows([
                YfSwitchRow(
                  icon: Ph.microphone,
                  title: micOn ? 'Mic is live' : 'Mic is off',
                  detail: primaryPhone == null
                      ? 'No phone connected'
                      : '${primaryPhone.name}${mic?.usedBy != null ? ', in ${mic!.usedBy}' : ''}',
                  value: micOn,
                  onChanged: (v) {
                    if (v) {
                      core.run(StartRole(primaryId, RoleId.mic));
                    } else {
                      core.run(StopRole(primaryId, RoleId.mic));
                    }
                  },
                ),
                YfSwitchRow(
                  icon: Ph.videoCamera,
                  title: camOn ? 'Webcam is on' : 'Webcam is off',
                  detail: primaryPhone == null
                      ? 'No phone connected'
                      : '${primaryPhone.name}, ${(cam?.settings['res'] as num?)?.toInt() ?? 1080}p',
                  value: camOn,
                  onChanged: (v) {
                    if (v) {
                      core.run(StartRole(primaryId, RoleId.camera));
                    } else {
                      core.run(StopRole(primaryId, RoleId.camera));
                    }
                  },
                ),
              ]),
              // 2x2 quick preset buttons
              for (final row in const [
                [('meeting', 'Meeting', Ph.videoCamera), ('gaming', 'Gaming', Ph.gameController)],
                [('presenting', 'Present', Ph.presentationChart), ('couch', 'Couch', Ph.couch)],
              ])
                Row(
                  spacing: YfSpace.s,
                  children: [
                    for (final item in row)
                      Expanded(
                        child: YfQuietButton(
                          label: item.$2,
                          icon: item.$3,
                          onPage: true,
                          onTap: () => core.run(StartPreset(item.$1)),
                        ),
                      ),
                  ],
                ),
              YfCard.rows([
                YfSliderRow(
                  label: 'Volume',
                  icon: Ph.speakerHigh,
                  value: vol.toDouble(),
                  onChanged: (v) => core.run(SetVolume(v / 100.0)),
                ),
                for (final phone in phones.take(2))
                  YfRow(
                    icon: Ph.deviceMobile,
                    title: phone.name,
                    detail: [if (phone.battery != null) '${phone.battery}%', ?phone.via].join(', '),
                    trailing: YfIconButton(
                      icon: Ph.bellRinging,
                      label: 'Ring ${phone.name}',
                      size: 44,
                      onTap: () => core.run(RingDevice(phone.id)),
                    ),
                  ),
              ]),
              YfQuietButton(
                label: 'Stop all',
                icon: Ph.stop,
                danger: true,
                onTap: () => core.run(const StopAll()),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
