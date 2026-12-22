import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/models.dart';

/// The single boundary between screens and the underlying Rust/fake core.
abstract interface class CoreApi {
  CoreState get now;

  /// Emits a new value on every change, and delivers the latest value first on listen.
  Stream<CoreState> get states;

  /// One-shot events: toasts, ring requests, keyframe requests, RTC signals.
  Stream<CoreEvent> get events;

  /// Audio levels 0..1 at ~20 Hz (last 24 values).
  Stream<List<double>> levels(RoleId role);

  /// Live preview frames (computer only, at most 15 fps).
  Stream<PreviewFrame> preview(String deviceId);

  /// Executes a command; throws [AppFailure] on failure.
  Future<void> run(Command c);

  /// Sends a high-frequency input event; never waits, never throws.
  void input(InputEvent e);

  Future<void> dispose();
}

final coreProvider = Provider<CoreApi>((ref) => throw UnimplementedError('Override coreProvider'));

final stateProvider = StreamProvider<CoreState>((ref) => ref.watch(coreProvider).states);
