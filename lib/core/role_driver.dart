import 'dart:async';

import 'package:yfph/core/models.dart';

/// Platform/media driver for one phone role (camera, mic, sound, screen, gamepad, etc.).
abstract interface class RoleDriver {
  RoleId get role;
  Future<void> start(Map<String, Object?> settings);
  Future<void> change(Map<String, Object?> settings);
  Future<void> stop();
}

/// Roles that cannot do anything without the phone's own hardware.
const _needsDriver = {
  RoleId.camera,
  RoleId.mic,
  RoleId.pcSound,
  RoleId.phoneSound,
  RoleId.phoneScreen,
  RoleId.gamepad,
  RoleId.scan,
  RoleId.watch,
  RoleId.dictate,
  RoleId.access,
  RoleId.avatar,
};

/// Roles that Android and iPhone only let an app start while it is on the screen.
const _needsForeground = {
  RoleId.camera,
  RoleId.scan,
  RoleId.watch,
  RoleId.mic,
  RoleId.dictate,
  RoleId.access,
  RoleId.avatar,
  RoleId.phoneSound,
  RoleId.phoneScreen,
};

/// Manages local [RoleDriver] lifecycles with L5 state-machine guarantees:
/// `off -> starting -> on | paused | failed | off`, 10-second start timeout, and stop during
/// starting ends in `off`. The phone's Rust core decides when roles pause and come back.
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

  /// Both are set by whoever knows the screen of the phone.
  bool Function()? isAppForeground;
  final DeviceKind deviceKind;
  Future<void> Function(RoleId role)? onAndroidBackgroundPrompt;

  final Map<RoleId, RoleDriver> _drivers = {};
  final Map<RoleId, RoleStatus> _statuses = {};
  final Map<RoleId, int> _generations = {};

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
        _needsForeground.contains(role) &&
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
        final paused = RoleStatus(
          run: RoleRun.paused,
          settings: settings,
          problem: const AppFailure(FailureCode.inUse, 'Open yfph on your phone to go on'),
        );
        _set(role, paused);
        return paused;
      }
    }

    final gen = (_generations[role] ?? 0) + 1;
    _generations[role] = gen;
    _set(role, RoleStatus(run: RoleRun.starting, settings: settings));

    final driver = _drivers[role];
    if (driver == null) {
      // Roles like the touchpad only send touches and need nothing. The others say so.
      final status = _needsDriver.contains(role)
          ? RoleStatus(
              run: RoleRun.failed,
              settings: settings,
              problem: AppFailure.fromCode(FailureCode.notSupported),
            )
          : RoleStatus(run: RoleRun.on, settings: settings);
      _set(role, status);
      return status;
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
}
