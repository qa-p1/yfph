import 'dart:async';

import 'package:battery_plus/battery_plus.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_webrtc/flutter_webrtc.dart' show MediaStream;
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/bluetooth_keyboard.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/phone_system.dart';
import 'package:yfph/core/real_core.dart';
import 'package:yfph/media/access_sender.dart';
import 'package:yfph/media/avatar_sender.dart';
import 'package:yfph/media/background.dart';
import 'package:yfph/media/camera_sender.dart';
import 'package:yfph/media/care.dart';
import 'package:yfph/media/dictate_sender.dart';
import 'package:yfph/media/mic_sender.dart';
import 'package:yfph/media/pad_sender.dart';
import 'package:yfph/media/phone_audio.dart';
import 'package:yfph/media/phone_cast.dart';
import 'package:yfph/media/phone_desk.dart';
import 'package:yfph/media/phone_edge.dart';
import 'package:yfph/media/screen_player.dart';
import 'package:yfph/media/sound_player.dart';
import 'package:yfph/media/watch_sender.dart';

/// All hardware of this phone that a computer can use. Null on computers and with made-up devices.
final phoneMediaProvider = Provider<PhoneMedia?>((ref) => null);

/// Why the camera sends less than asked for, or null.
final careNoticeProvider = Provider<String?>((ref) {
  final n = ref.watch(phoneMediaProvider)?.careNotice;
  if (n == null) return null;
  void changed() => ref.invalidateSelf();
  n.addListener(changed);
  ref.onDispose(() => n.removeListener(changed));
  return n.value;
});

/// Connects the phone's camera, mic, speaker and controller with the core, keeps them running in the
/// background, and goes easy on battery and heat.
class PhoneMedia with WidgetsBindingObserver {
  PhoneMedia(this.core, {PhoneSystem? system, BluetoothKeyboard? bluetooth})
    : system = system ?? PhoneSystem.instance,
      bluetooth = bluetooth ?? BluetoothKeyboard.instance {
    final audio = PhoneAudio();
    camera = CameraSender(core, onTake: _freeCamera);
    deskCamera = CameraSender(
      core,
      role: RoleId.scan,
      stream: 'desk',
      lens: 'back',
      onTake: _freeCamera,
    );
    watch = WatchSender(
      core,
      CameraSender(
        core,
        role: RoleId.watch,
        stream: 'watch',
        lens: 'back',
        onTake: _freeCamera,
        audio: audio,
      ),
      this.system,
    );
    mic = MicSender(core, audio: audio, headphones: this.system.headphones);
    sound = SoundPlayer(core, audio: audio);
    pad = PadSender(core);
    screens = {for (final r in screenStreams.keys) r: ScreenPlayer(core, r)};
    final dictate = DictateSender(core, audio: audio);
    access = AccessSender(
      camera: CameraSender(core, role: RoleId.access, stream: 'head', onTake: _freeCamera),
      voice: DictateSender(core, audio: audio, role: RoleId.access, stream: 'order'),
    );
    avatar = AvatarSender(
      camera: CameraSender(core, role: RoleId.avatar, stream: 'avatar', onTake: _freeCamera),
      mask: ScreenPlayer(core, RoleId.avatar, stream: 'mask'),
    );
    [
      camera,
      avatar,
      deskCamera,
      watch,
      mic,
      dictate,
      access,
      sound,
      pad,
      ...screens.values,
    ].forEach(core.addDriver);
    if (core.deviceKind == DeviceKind.android) {
      Future<void> stop(RoleId r) => core.run(StopRole(core.now.me.id, r));
      core
        ..addDriver(PhoneScreenSender(core, allow: background.allowCast, onEnded: stop))
        ..addDriver(PhoneSoundSender(core, allow: background.allowCast, onEnded: stop));
    }
    desk = PhoneDesk(core, this.system);
    edge = PhoneEdge(core, this.system);
    this.bluetooth.addListener(_onBluetooth);
    core.watchForeground(
      () =>
          (WidgetsBinding.instance.lifecycleState ?? AppLifecycleState.resumed) ==
          AppLifecycleState.resumed,
      _askToOpen,
    );
  }

  final RealCore core;
  final PhoneSystem system;
  late final CameraSender camera;

  /// The same camera, but looking at the desk.
  late final CameraSender deskCamera;

  /// The same camera, watching a room.
  late final WatchSender watch;

  /// The same camera, looking at the face that moves the mouse, and the voice for orders.
  late final AccessSender access;

  /// The same camera, looking at the person behind an avatar.
  late final AvatarSender avatar;

  List<CameraSender> get cameras => [
    camera,
    deskCamera,
    watch.camera,
    access.camera,
    avatar.camera,
  ];

  /// What the camera sends right now, for whatever it is used.
  MediaStream? get cameraNow => cameras.map((c) => c.picture.value).nonNulls.firstOrNull;

  Future<void> _freeCamera(RoleId next) async {
    for (final c in cameras) {
      if (c.role == next || c.picture.value == null) continue;
      await c.stop();
      if (c.role == RoleId.access && AccessSender.usesVoice(_settings(c.role))) {
        // The orders go on without the head.
        await core.run(ChangeRole(core.now.me.id, c.role, const {'head': false, 'eyes': false}));
        continue;
      }
      await core.run(StopRole(core.now.me.id, c.role));
    }
  }

  late final MicSender mic;
  late final SoundPlayer sound;
  late final PadSender pad;

  /// This phone on the screen of the computer.
  late final PhoneDesk desk;
  late final PhoneEdge edge;

  /// The screens of the computer, by the role that shows them.
  late final Map<RoleId, ScreenPlayer> screens;

  /// Why the picture is smaller than asked for, or null.
  final ValueNotifier<String?> careNotice = ValueNotifier(null);

  late final BackgroundSession background = BackgroundSession(
    onStopAll: () => core.run(const StopAll()),
    onPauseMicForCall: () => mic.change(const {'muted': true}),
    onResumeMicAfterCall: () => mic.change({'muted': _settings(RoleId.mic)['muted'] ?? false}),
  );
  final _care = Care();
  final _battery = Battery();
  Timer? _look;
  StreamSubscription<CoreState>? _states;
  Set<RoleId> _live = const {};
  (int, bool, bool)? _told;
  AccessUse _uses = (face: false, voice: false);
  RoleId? _pausedByLeaving;

  Map<String, Object?> _settings(RoleId r) =>
      core.now.roles[core.now.me.id]?[r]?.settings ?? const {};

  void start() {
    system.listen();
    system.inCall.addListener(
      () => unawaited(background.onPhoneCallStateChanged(inCall: system.inCall.value)),
    );
    system.hot.addListener(() => unawaited(_health()));
    WidgetsBinding.instance.addObserver(this);
    _states = core.states.listen(_onState);
    _look = Timer.periodic(const Duration(seconds: 20), (_) => unawaited(_health()));
    unawaited(_health());
  }

  void _onState(CoreState s) {
    final live = {
      for (final e in (s.roles[s.me.id] ?? const <RoleId, RoleStatus>{}).entries)
        if (const {RoleRun.on, RoleRun.starting, RoleRun.paused}.contains(e.value.run)) e.key,
    };
    final easy = live.contains(RoleId.access)
        ? _settings(RoleId.access)
        : const <String, Object?>{};
    final uses = (face: AccessSender.usesFace(easy), voice: AccessSender.usesVoice(easy));
    if (live.length == _live.length && live.containsAll(_live) && uses == _uses) return;
    _live = live;
    _uses = uses;
    unawaited(background.syncLiveRoles(live, access: uses));
  }

  Future<void> _health() async {
    int level;
    bool charging;
    try {
      level = await _battery.batteryLevel;
      final state = await _battery.batteryState;
      charging = state == BatteryState.charging || state == BatteryState.full;
    } catch (_) {
      return;
    }
    final hot = system.hot.value;
    final now = (level, charging, hot);
    if (now != _told) {
      _told = now;
      await core.reportPhoneHealth(battery: level, charging: charging, hot: hot);
    }
    final before = _care.current;
    final set = core.now.settings;
    // Someone who switched the care off gets full quality until the phone itself gives up.
    final care = _care.level(
      set['save_battery'] == false ? 100 : level,
      charging,
      hot && set['cool_when_hot'] != false,
    );
    if (care == before) return;
    careNotice.value = care.notice;
    // The choice in the settings stays; only what the camera does now changes.
    for (final c in cameras) {
      // A phone that watches is as small as it gets already.
      if (c.picture.value == null) continue;
      if (const {RoleId.watch, RoleId.access, RoleId.avatar}.contains(c.role)) continue;
      await c.change(care.cameraOverrides ?? _settings(c.role));
    }
  }

  /// A computer wants the camera while another app is open. A notification brings the person back.
  Future<void> _askToOpen(RoleId role) async {
    final pc = core.now.devices.where((d) => d.kind.isComputer && d.active).firstOrNull;
    await system.call<void>('nudge', {
      'title': '${pc?.name ?? 'Your computer'} wants to use this phone',
      'text': 'Tap to open yfph and go on.',
    });
  }

  /// The phone as a Bluetooth keyboard and gamepad.
  final BluetoothKeyboard bluetooth;

  void _onBluetooth() {
    final on = bluetooth.inUse != null;
    core.inputElsewhere = on ? bluetooth.send : null;
    pad.elsewhere = on ? bluetooth.sendPad : null;
  }

  /// iPhone stops the camera of an app that is not on the screen. The computer is told, and the
  /// camera comes back by itself.
  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (core.deviceKind == DeviceKind.android) {
      if (state != AppLifecycleState.resumed) return;
      unawaited(system.call<void>('nudge', null));
      final mine = core.now.roles[core.now.me.id] ?? const <RoleId, RoleStatus>{};
      for (final e in mine.entries) {
        if (e.value.run == RoleRun.paused) unawaited(core.resumeRole(e.key));
      }
      return;
    }
    final mine = core.now.roles[core.now.me.id];
    final on = cameras.map((c) => c.role).where((r) => mine?[r]?.run == RoleRun.on).firstOrNull;
    if (state == AppLifecycleState.paused && on != null) {
      _pausedByLeaving = on;
      unawaited(core.pauseRole(on, 'Open yfph on your iPhone to continue'));
    } else if (state == AppLifecycleState.resumed) {
      final back = _pausedByLeaving;
      _pausedByLeaving = null;
      if (back != null) unawaited(core.resumeRole(back));
    }
  }

  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    _look?.cancel();
    unawaited(_states?.cancel());
    desk.dispose();
    edge.dispose();
    watch.dispose();
    bluetooth.removeListener(_onBluetooth);
  }
}
