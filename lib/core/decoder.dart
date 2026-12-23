import 'dart:convert';
import 'dart:typed_data';

import 'package:yfph/core/commands.dart';
import 'package:yfph/core/models.dart';

/// Envelopes pushed from `yfph-engine` (IPC kind 0) and `yfph_bridge` (`StreamSink<String>`).
sealed class CorePush {
  const CorePush();
}

final class StatePush extends CorePush {
  const StatePush(this.state);
  final CoreState state;
}

final class EventPush extends CorePush {
  const EventPush(this.event);
  final CoreEvent event;
}

final class LevelsPush extends CorePush {
  const LevelsPush({required this.role, required this.values});
  final RoleId role;
  final List<double> values;
}

/// The phone's own core tells the app what to do with the hardware of this phone.
final class LocalPush extends CorePush {
  const LocalPush({
    required this.what,
    required this.deviceId,
    required this.role,
    required this.settings,
  });

  /// `start`, `change` or `stop`.
  final String what;

  /// The computer it is for.
  final String deviceId;
  final RoleId role;
  final Map<String, Object?> settings;
}

final class CommandAckPush extends CorePush {
  const CommandAckPush(this.id);
  final int id;
}

final class CommandErrorPush extends CorePush {
  const CommandErrorPush(this.id, this.failure);
  final int id;
  final AppFailure failure;
}

final class UnknownPush extends CorePush {
  const UnknownPush(this.raw);
  final Map<String, Object?> raw;
}

/// Shared decoder used by both `RealCore` (phone bridge) and `EngineCore` (computer IPC).
class CoreDecoder {
  const CoreDecoder();

  /// Decodes a JSON push line from the engine or phone bridge.
  CorePush decodePush(String rawJson) {
    final decoded = jsonDecode(rawJson);
    if (decoded is! Map) {
      return const UnknownPush({});
    }
    final map = {for (final e in decoded.entries) e.key.toString(): e.value};

    if (map['state'] is Map) {
      return StatePush(CoreState.fromJson(_asMap(map['state'])));
    }
    if (map['event'] is Map) {
      return EventPush(CoreEvent.fromJson(_asMap(map['event'])));
    }
    if (map['levels'] is Map) {
      final lvl = _asMap(map['levels']);
      final role = RoleId.fromWire(lvl['role'] as String?);
      final rawList = lvl['v'] as List<Object?>? ?? const [];
      final values = [for (final n in rawList) (n as num).toDouble()];
      return LevelsPush(role: role, values: values);
    }
    if (map['local'] is Map) {
      final l = _asMap(map['local']);
      return LocalPush(
        what: l['do'] as String? ?? '',
        deviceId: l['device_id'] as String? ?? '',
        role: RoleId.fromWire(l['role'] as String?),
        settings: _asMap(l['settings']),
      );
    }
    final id = (map['id'] as num?)?.toInt();
    if (id != null) {
      if (map['ok'] == true) {
        return CommandAckPush(id);
      }
      if (map['error'] is Map) {
        return CommandErrorPush(id, AppFailure.fromJson(_asMap(map['error'])));
      }
    }
    return UnknownPush(map);
  }

  /// Decodes a binary IPC kind-1 preview frame:
  /// `[dev_id_len: u8][dev_id utf8][width: u16 BE][height: u16 BE][rgba bytes]`.
  PreviewFrame? decodePreview(Uint8List payload) {
    if (payload.length < 5) return null;
    final idLen = payload[0];
    if (payload.length < 1 + idLen + 4) return null;
    final deviceId = utf8.decode(payload.sublist(1, 1 + idLen), allowMalformed: true);
    final header = ByteData.sublistView(payload, 1 + idLen, 1 + idLen + 4);
    final width = header.getUint16(0, Endian.big);
    final height = header.getUint16(2, Endian.big);
    final rgba = payload.sublist(1 + idLen + 4);
    if (width == 0 || height == 0 || rgba.length != width * height * 4) {
      return null;
    }
    return PreviewFrame(deviceId: deviceId, width: width, height: height, rgba: rgba);
  }

  /// Decodes a wire protocol message JSON object.
  WireMessage decodeWireMessage(String rawJson) {
    final decoded = jsonDecode(rawJson);
    return WireMessage.fromJson(_asMap(decoded));
  }

  /// Decodes a [Command] JSON object.
  Command decodeCommand(String rawJson) {
    final decoded = jsonDecode(rawJson);
    return Command.fromJson(_asMap(decoded));
  }

  /// Parses an [AppFailure] from a JSON string or falls back cleanly without leaking raw errors.
  AppFailure decodeFailure(String rawJson) {
    try {
      final decoded = jsonDecode(rawJson);
      if (decoded is Map) {
        return AppFailure.fromJson(_asMap(decoded));
      }
    } catch (_) {}
    return AppFailure.fromCode(FailureCode.unknown);
  }

  static Map<String, Object?> _asMap(Object? value) {
    if (value is Map<String, Object?>) return value;
    if (value is Map) return {for (final e in value.entries) e.key.toString(): e.value};
    return const {};
  }
}
