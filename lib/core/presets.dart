import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';

/// Result of starting a [Preset] across its target roles (C5).
class PresetRunResult {
  const PresetRunResult({required this.started, required this.failures});

  final List<RoleId> started;
  final Map<RoleId, AppFailure> failures;

  bool get hasFailures => failures.isNotEmpty;
}

/// Runs and stops [Preset]s cleanly (C5):
/// - Starts all preset roles together; if one fails, the others remain on and failures are returned.
/// - Remembers which roles were already active before the preset started, so stopping the preset
///   only stops the roles it started and leaves pre-existing roles running!
class PresetRunner {
  PresetRunner(this._core, {String? phoneId}) : _phoneIdOverride = phoneId;

  final CoreApi _core;
  final String? _phoneIdOverride;

  String? _activePresetId;
  final Set<RoleId> _startedByPreset = {};

  String? get activePresetId => _activePresetId;
  Set<RoleId> get startedRoles => Set.unmodifiable(_startedByPreset);

  String get _targetPhoneId => _phoneIdOverride ?? _core.now.me.id;

  /// Starts all roles listed in [preset]. Partial failures do not abort the other roles.
  Future<PresetRunResult> start(Preset preset) async {
    final phoneId = _targetPhoneId;
    final currentRoles = _core.now.roles[phoneId] ?? const <RoleId, RoleStatus>{};
    final alreadyOn = <RoleId>{
      for (final e in currentRoles.entries)
        if (e.value.run == RoleRun.on || e.value.run == RoleRun.starting) e.key,
    };

    _activePresetId = preset.id;
    _startedByPreset.clear();

    final started = <RoleId>[];
    final failures = <RoleId, AppFailure>{};

    await Future.wait([
      for (final pr in preset.roles)
        () async {
          try {
            await _core.run(StartRole(phoneId, pr.role, pr.settings));
            started.add(pr.role);
            if (!alreadyOn.contains(pr.role)) {
              _startedByPreset.add(pr.role);
            }
          } on AppFailure catch (f) {
            failures[pr.role] = f;
          } catch (_) {
            failures[pr.role] = AppFailure.fromCode(FailureCode.unknown);
          }
        }(),
    ]);

    return PresetRunResult(started: started, failures: failures);
  }

  /// Stops only the roles that were started by the active preset; leaves roles that were
  /// already on beforehand untouched.
  Future<void> stop() async {
    final phoneId = _targetPhoneId;
    final toStop = Set<RoleId>.of(_startedByPreset);
    _startedByPreset.clear();
    _activePresetId = null;

    for (final role in toStop) {
      try {
        await _core.run(StopRole(phoneId, role));
      } catch (_) {}
    }
  }
}
