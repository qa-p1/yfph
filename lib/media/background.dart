import 'dart:async';
import 'dart:io';

import 'package:flutter_foreground_task/flutter_foreground_task.dart';
import 'package:yfph/core/log.dart';
import 'package:yfph/core/models.dart';

/// Manages Android foreground service notifications (with a one-tap Stop action)
/// and pauses/resumes the microphone cleanly around incoming phone calls (M8).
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
  Set<RoleId> _liveRoles = const {};

  bool get isServiceRunning => _serviceRunning;
  bool get isMicPausedByCall => _micPausedByCall;

  /// Updates the Android foreground service notification whenever live roles change.
  Future<void> syncLiveRoles(Set<RoleId> liveRoles) async {
    _liveRoles = Set<RoleId>.of(liveRoles);
    final needsService = liveRoles.any(
      (r) => r == RoleId.camera || r == RoleId.mic || r == RoleId.pcSound || r == RoleId.phoneSound,
    );
    if (!Platform.isAndroid) {
      _serviceRunning = needsService;
      return;
    }
    if (needsService) {
      final summary = _summaryText(liveRoles);
      if (!_serviceRunning) {
        try {
          await FlutterForegroundTask.startService(
            notificationTitle: 'yfph is sharing',
            notificationText: summary,
            notificationButtons: const [NotificationButton(id: 'stop_all', text: 'Stop all')],
          );
          _serviceRunning = true;
        } catch (e) {
          YfLog.warn('background', 'could not start foreground service: $e');
        }
      } else {
        try {
          await FlutterForegroundTask.updateService(
            notificationTitle: 'yfph is sharing',
            notificationText: summary,
          );
        } catch (_) {}
      }
    } else if (_serviceRunning) {
      try {
        await FlutterForegroundTask.stopService();
      } catch (_) {}
      _serviceRunning = false;
    }
  }

  /// Handles notification "Stop all" tap.
  Future<void> handleNotificationButton(String id) async {
    if (id == 'stop_all') {
      await onStopAll();
    }
  }

  /// Called by OS audio-interruption / telephony hooks when a phone call begins or ends (M8).
  Future<void> onPhoneCallStateChanged({required bool inCall}) async {
    if (inCall && _liveRoles.contains(RoleId.mic) && !_micPausedByCall) {
      _micPausedByCall = true;
      await onPauseMicForCall();
    } else if (!inCall && _micPausedByCall) {
      _micPausedByCall = false;
      await onResumeMicAfterCall();
    }
  }

  static String _summaryText(Set<RoleId> roles) {
    final labels = <String>[
      if (roles.contains(RoleId.camera)) 'Camera',
      if (roles.contains(RoleId.mic)) 'Mic',
      if (roles.contains(RoleId.pcSound)) 'PC sound',
      if (roles.contains(RoleId.phoneSound)) 'Phone sound',
    ];
    return labels.isEmpty ? 'Live session active' : '${labels.join(' and ')} live';
  }
}
