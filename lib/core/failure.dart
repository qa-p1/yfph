import 'package:flutter/foundation.dart';

/// Machine-readable failure codes from docs/architecture.md.
enum FailureCode {
  wrongCode('wrong_code'),
  oldCode('old_code'),
  notOurs('not_ours'),
  notFound('not_found'),
  refused('refused'),
  linkLost('link_lost'),
  noPermission('no_permission'),
  inUse('in_use'),
  notSupported('not_supported'),
  needsSetup('needs_setup'),
  tooHot('too_hot'),
  engineDown('engine_down'),
  unknown('unknown');

  const FailureCode(this.wire);
  final String wire;

  static FailureCode fromWire(String? value) {
    for (final c in values) {
      if (c.wire == value) return c;
    }
    return FailureCode.unknown;
  }

  String get defaultMessage => switch (this) {
    FailureCode.wrongCode => 'That code did not match. Try the six digits shown on your computer.',
    FailureCode.oldCode => 'That code is old. Make a new one on your computer.',
    FailureCode.notOurs => "That code isn't from yfph.",
    FailureCode.notFound => 'Nothing found. Check that both are on the same Wi-Fi.',
    FailureCode.refused => 'The other device refused the connection.',
    FailureCode.linkLost => 'Connection lost. Reconnecting automatically.',
    FailureCode.noPermission => 'Permission is needed before this can start.',
    FailureCode.inUse => 'Another app is already using this hardware.',
    FailureCode.notSupported => 'This device does not support that feature.',
    FailureCode.needsSetup => 'One-time setup is needed on your computer.',
    FailureCode.tooHot => 'Your phone is warm, so video quality was lowered.',
    FailureCode.engineDown => 'The yfph engine stopped. Try starting it again.',
    FailureCode.unknown => 'Something went wrong. Try again.',
  };

  String? get defaultFix => switch (this) {
    FailureCode.wrongCode => 'Try again',
    FailureCode.oldCode => 'Scan again',
    FailureCode.notFound => 'Help and fixes',
    FailureCode.linkLost => 'Reconnect',
    FailureCode.noPermission => 'Open settings',
    FailureCode.needsSetup => 'Set up',
    FailureCode.engineDown => 'Try again',
    _ => null,
  };
}

/// User-facing failure with a plain sentence and optional fix action label.
@immutable
class AppFailure implements Exception {
  const AppFailure(this.code, this.message, {this.fix});

  factory AppFailure.of(FailureCode code, {String? message, String? fix}) =>
      AppFailure(code, message ?? code.defaultMessage, fix: fix ?? code.defaultFix);

  factory AppFailure.fromCode(FailureCode code) => AppFailure.of(code);

  factory AppFailure.fromJson(Map<String, Object?> json) {
    final code = FailureCode.fromWire(json['code'] as String?);
    final msg = json['message'] as String?;
    return AppFailure(
      code,
      (msg == null || msg.isEmpty) ? code.defaultMessage : msg,
      fix: json['fix'] as String?,
    );
  }

  final FailureCode code;
  final String message;
  final String? fix;

  AppFailure copyWith({FailureCode? code, String? message, String? fix, bool clearFix = false}) =>
      AppFailure(
        code ?? this.code,
        message ?? this.message,
        fix: clearFix ? null : (fix ?? this.fix),
      );

  Map<String, Object?> toJson() => {
    'code': code.wire,
    'message': message,
    if (fix != null) 'fix': fix,
  };

  @override
  bool operator ==(Object other) =>
      other is AppFailure && other.code == code && other.message == message && other.fix == fix;

  @override
  int get hashCode => Object.hash(code, message, fix);

  @override
  String toString() => 'AppFailure(${code.wire}: $message)';
}
