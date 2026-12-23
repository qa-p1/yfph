import 'dart:async';

import 'package:yfph/core/models.dart';

/// Platform/media driver for one phone role (camera, mic, sound, screen, gamepad, etc.).
abstract interface class RoleDriver {
  RoleId get role;
  Future<void> start(Map<String, Object?> settings);
  Future<void> change(Map<String, Object?> settings);
  Future<void> stop();
}

/// Manages local [RoleDriver] lifecycles with L5 state-machine guarantees:
/// `off -> starting -> on | paused | failed | off`, 10-second start timeout,
/// stop-during-starting cancels cleanly into `off`, link loss pauses and reconnect restores.
class RoleDriverHost {
  RoleDriverHost({
    this.startTimeout = const Duration(seconds: 10),
    this.onStateChange,
    this.isAppForeground,
    this.deviceKind = DeviceKind.android,
    this.onAndroidBackgroundPrompt,
  });

  final Duration startTimeout;
  final void Function(RoleId role, RoleStatus status)? onStateChange;
  final bool Function()? isAppForeground;
  final DeviceKind deviceKind;
  final Future<void> Function(RoleId role)? onAndroidBackgroundPrompt;

  final Map<RoleId, RoleDriver> _drivers = {};
  final Map<RoleId, RoleStatus> _statuses = {};
  final Map<RoleId, int> _generations = {};
  final Map<RoleId, Map<String, Object?>> _pausedSettings = {};

  void addDriver(RoleDriver driver) {
    _drivers[driver.role] = driver;
  }

  RoleDriver? driverFor(RoleId role) => _drivers[role];

  Map<RoleId, RoleStatus> get statuses => Map.unmodifiable(_statuses);

  RoleStatus statusOf(RoleId role) => _statuses[role] ?? const RoleStatus(run: RoleRun.off);

  void _set(RoleId role, RoleStatus status) {
    _statuses[role] = status;
    onStateChange?.call(role, status);
  }

  /// Starts [role] with [settings]. If [fromRemote] is true while the phone app is
  /// backgrounded for camera/mic, prompts on Android or fails with the iPhone message.
  Future<RoleStatus> start(
    RoleId role,
    Map<String, Object?> settings, {
    bool fromRemote = false,
  }) async {
    if (fromRemote &&
        (role == RoleId.camera || role == RoleId.mic) &&
        isAppForeground != null &&
        !isAppForeground!()) {
      if (deviceKind == DeviceKind.ios) {
        final failed = RoleStatus(
          run: RoleRun.failed,
          settings: settings,
          problem: const AppFailure(FailureCode.noPermission, 'Open yfph on your iPhone'),
        );
        _set(role, failed);
        return failed;
      }
      if (deviceKind == DeviceKind.android) {
        await onAndroidBackgroundPrompt?.call(role);
        final paused = RoleStatus(run: RoleRun.paused, settings: settings);
        _pausedSettings[role] = Map<String, Object?>.of(settings);
        _set(role, paused);
        return paused;
      }
    }

    final gen = (_generations[role] ?? 0) + 1;
    _generations[role] = gen;
    _pausedSettings.remove(role);
    _set(role, RoleStatus(run: RoleRun.starting, settings: settings));

    final driver = _drivers[role];
    if (driver == null) {
      if (_generations[role] != gen) return statusOf(role);
      final on = RoleStatus(run: RoleRun.on, settings: settings);
      _set(role, on);
      return on;
    }

    try {
      await driver
          .start(settings)
          .timeout(
            startTimeout,
            onTimeout: () => throw const AppFailure(
              FailureCode.linkLost,
              'Starting took too long. Try again.',
              fix: 'Try again',
            ),
          );
      if (_generations[role] != gen) {
        // Stopped while starting: ensure driver is cleaned up and stay off.
        try {
          await driver.stop();
        } catch (_) {}
        return statusOf(role);
      }
      final on = RoleStatus(run: RoleRun.on, settings: settings);
      _set(role, on);
      return on;
    } on AppFailure catch (f) {
      if (_generations[role] != gen) return statusOf(role);
      final failed = RoleStatus(run: RoleRun.failed, settings: settings, problem: f);
      _set(role, failed);
      return failed;
    } catch (_) {
      if (_generations[role] != gen) return statusOf(role);
      final failed = RoleStatus(
        run: RoleRun.failed,
        settings: settings,
        problem: AppFailure.fromCode(FailureCode.unknown),
      );
      _set(role, failed);
      return failed;
    }
  }

  Future<RoleStatus> change(RoleId role, Map<String, Object?> patch) async {
    final prev = statusOf(role);
    final merged = {...prev.settings, ...patch};
    final driver = _drivers[role];
    if (driver != null && prev.run == RoleRun.on) {
      try {
        await driver.change(merged);
      } on AppFailure catch (f) {
        final failed = prev.copyWith(run: RoleRun.failed, settings: merged, problem: f);
        _set(role, failed);
        return failed;
      } catch (_) {
        final failed = prev.copyWith(
          run: RoleRun.failed,
          settings: merged,
          problem: AppFailure.fromCode(FailureCode.unknown),
        );
        _set(role, failed);
        return failed;
      }
    }
    final next = prev.copyWith(settings: merged);
    _set(role, next);
    return next;
  }

  Future<void> stop(RoleId role) async {
    _generations[role] = (_generations[role] ?? 0) + 1;
    _pausedSettings.remove(role);
    final driver = _drivers[role];
    if (driver != null) {
      try {
        await driver.stop();
      } catch (_) {}
    }
    _set(role, const RoleStatus(run: RoleRun.off));
  }

  Future<void> stopAll() async {
    final active = [
      for (final e in _statuses.entries)
        if (e.value.run != RoleRun.off) e.key,
    ];
    for (final role in active) {
      await stop(role);
    }
  }

  /// Called when the link drops: active roles pause and remember their settings for reconnect.
  Future<void> onLinkLost() async {
    for (final e in _statuses.entries.toList()) {
      if (e.value.run == RoleRun.on || e.value.run == RoleRun.starting) {
        _generations[e.key] = (_generations[e.key] ?? 0) + 1;
        _pausedSettings[e.key] = Map<String, Object?>.of(e.value.settings);
        final driver = _drivers[e.key];
        if (driver != null) {
          try {
            await driver.stop();
          } catch (_) {}
        }
        _set(e.key, e.value.copyWith(run: RoleRun.paused));
      }
    }
  }

  /// Called when the link returns: restarts all previously paused roles.
  Future<void> onLinkRestored() async {
    final toResume = Map<RoleId, Map<String, Object?>>.of(_pausedSettings);
    _pausedSettings.clear();
    for (final e in toResume.entries) {
      await start(e.key, e.value);
    }
  }
}
