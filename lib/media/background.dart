import 'dart:async';
import 'dart:io';

import 'package:flutter_foreground_task/flutter_foreground_task.dart';
import 'package:yfph/core/log.dart';
import 'package:yfph/core/models.dart';

/// Runs in Android's service. Its only job is to pass on the taps in the notification.
@pragma('vm:entry-point')
void sharingServiceMain() => FlutterForegroundTask.setTaskHandler(_Taps());

class _Taps extends TaskHandler {
  @override
  Future<void> onStart(DateTime timestamp, TaskStarter starter) async {}

  @override
  void onRepeatEvent(DateTime timestamp) {}

  @override
  Future<void> onDestroy(DateTime timestamp, bool isTimeout) async {}

  @override
  void onNotificationButtonPressed(String id) => FlutterForegroundTask.sendDataToMain(id);

  @override
  void onNotificationPressed() => FlutterForegroundTask.launchApp();
}

/// What easy control needs of the phone right now.
typedef AccessUse = ({bool face, bool voice});

/// Keeps the camera, mic and sound going while another app is open, with a notification that says
/// so and a Stop button. Also steps back from the mic during a phone call.
class BackgroundSession {
  BackgroundSession({
    required this.onStopAll,
    required this.onPauseMicForCall,
    required this.onResumeMicAfterCall,
  });

  final Future<void> Function() onStopAll;
  final Future<void> Function() onPauseMicForCall;
  final Future<void> Function() onResumeMicAfterCall;

  bool _serviceRunning = false;
  bool _micPausedByCall = false;
  bool _ready = false;
  Set<RoleId> _live = const {};
  Set<ForegroundServiceTypes> _types = const {};

  /// Whether the person allowed that the screen or its sound is taken. Android refuses the service
  /// for it before that.
  bool _mayCast = false;
  Future<void> _last = Future.value();

  bool get isServiceRunning => _serviceRunning;
  bool get isMicPausedByCall => _micPausedByCall;

  void _setUp() {
    if (_ready) return;
    _ready = true;
    FlutterForegroundTask.initCommunicationPort();
    FlutterForegroundTask.addTaskDataCallback((data) {
      if (data is String) unawaited(handleNotificationButton(data));
    });
    FlutterForegroundTask.init(
      androidNotificationOptions: AndroidNotificationOptions(
        channelId: 'sharing',
        channelName: 'While sharing',
        channelDescription: 'Shows that your camera, mic or sound is in use, with a Stop button.',
        onlyAlertOnce: true,
      ),
      iosNotificationOptions: const IOSNotificationOptions(showNotification: false),
      foregroundTaskOptions: ForegroundTaskOptions(
        eventAction: ForegroundTaskEventAction.nothing(),
        allowWakeLock: true,
        allowWifiLock: true,
      ),
    );
  }

  /// Follows what is live. Roles that wait for the link to come back count as live, because Android
  /// does not let an app open the camera again from the background.
  Future<void> syncLiveRoles(
    Set<RoleId> liveRoles, {
    AccessUse access = (face: false, voice: false),
  }) {
    _live = Set.of(liveRoles);
    _access = access;
    return _last = _last.then((_) => _sync(_live));
  }

  /// The person said yes to the question of the system. The service has to run before the taking
  /// starts, so [role] counts as live already.
  Future<void> allowCast(RoleId role) {
    _mayCast = true;
    return syncLiveRoles({..._live, role}, access: _access);
  }

  AccessUse _access = (face: false, voice: false);

  static const _casting = {RoleId.phoneSound, RoleId.phoneScreen};

  Set<ForegroundServiceTypes> _typesFor(Set<RoleId> roles) => {
    for (final r in roles)
      ...switch (r) {
        RoleId.camera || RoleId.watch || RoleId.shoot || RoleId.scan || RoleId.avatar => {
          ForegroundServiceTypes.camera,
          if (r == RoleId.watch) ForegroundServiceTypes.microphone,
        },
        RoleId.mic || RoleId.dictate => {ForegroundServiceTypes.microphone},
        RoleId.access => {
          if (_access.face) ForegroundServiceTypes.camera,
          if (_access.voice) ForegroundServiceTypes.microphone,
        },
        RoleId.pcSound => {ForegroundServiceTypes.mediaPlayback},
        RoleId.phoneSound ||
        RoleId.phoneScreen when _mayCast => {ForegroundServiceTypes.mediaProjection},
        _ => const <ForegroundServiceTypes>{},
      },
  };

  Future<void> _sync(Set<RoleId> roles) async {
    if (!roles.any(_casting.contains)) _mayCast = false;
    final types = _typesFor(roles);
    if (!Platform.isAndroid) {
      _serviceRunning = types.isNotEmpty;
      return;
    }
    if (types.isEmpty) {
      if (_serviceRunning) await FlutterForegroundTask.stopService();
      _serviceRunning = false;
      _types = const {};
      return;
    }
    _setUp();
    final text = _summaryText(roles);
    if (_serviceRunning && _types.containsAll(types)) {
      await FlutterForegroundTask.updateService(notificationText: text);
      return;
    }
    if (_serviceRunning) await FlutterForegroundTask.stopService();
    if (await FlutterForegroundTask.checkNotificationPermission() !=
        NotificationPermission.granted) {
      await FlutterForegroundTask.requestNotificationPermission();
    }
    final got = await FlutterForegroundTask.startService(
      serviceTypes: types.toList(),
      notificationTitle: 'yfph is sharing',
      notificationText: text,
      notificationButtons: const [NotificationButton(id: 'stop_all', text: 'Stop all')],
      callback: sharingServiceMain,
    );
    _serviceRunning = got is ServiceRequestSuccess;
    _types = _serviceRunning ? types : const {};
    if (got is ServiceRequestFailure) YfLog.warn('background', 'service: ${got.error.runtimeType}');
  }

  /// Handles notification "Stop all" tap.
  Future<void> handleNotificationButton(String id) async {
    if (id == 'stop_all') await onStopAll();
  }

  /// A phone call begins or ends.
  Future<void> onPhoneCallStateChanged({required bool inCall}) async {
    if (inCall && _live.contains(RoleId.mic) && !_micPausedByCall) {
      _micPausedByCall = true;
      await onPauseMicForCall();
    } else if (!inCall && _micPausedByCall) {
      _micPausedByCall = false;
      await onResumeMicAfterCall();
    }
  }

  static String _summaryText(Set<RoleId> roles) {
    final labels = [
      if (roles.contains(RoleId.camera)) 'Camera',
      if (roles.contains(RoleId.mic)) 'Mic',
      if (roles.contains(RoleId.pcSound)) 'PC sound',
      if (roles.contains(RoleId.phoneSound)) 'Phone sound',
      if (roles.contains(RoleId.phoneScreen)) 'Phone screen',
      if (roles.contains(RoleId.watch)) 'Watch',
      if (roles.contains(RoleId.dictate)) 'Dictation',
      if (roles.contains(RoleId.access)) 'Easy control',
      if (roles.contains(RoleId.avatar)) 'Avatar',
      if (roles.contains(RoleId.scan)) 'Scan',
      if (roles.contains(RoleId.shoot)) 'Shoot',
    ];
    return labels.isEmpty ? 'Connected' : '${labels.join(' and ')} live';
  }
}
