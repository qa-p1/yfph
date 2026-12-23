import 'package:flutter/foundation.dart';
import 'package:yfph/core/models.dart';

/// Commands sent from Flutter UI to CoreApi (phone bridge or desktop engine).
@immutable
sealed class Command {
  const Command();

  String get tag;
  Map<String, Object?> toJson();

  factory Command.fromJson(Map<String, Object?> json) {
    final tag = json['t'] as String? ?? '';
    return switch (tag) {
      'pair.show' => const ShowPairing(),
      'pair.hide' => const HidePairing(),
      'pair.link' => PairWithLink(json['link'] as String? ?? ''),
      'pair.code' => PairWithCode(
        FoundDevice.fromJson(_mapOf(json['device'])),
        json['code'] as String? ?? '',
      ),
      'device.use' => UseDevice(json['id'] as String? ?? ''),
      'device.rename' => RenameDevice(json['id'] as String? ?? '', json['name'] as String? ?? ''),
      'device.forget' => ForgetDevice(json['id'] as String? ?? ''),
      'device.ring' => RingDevice(json['id'] as String? ?? ''),
      'role.start' => StartRole(
        json['phone_id'] as String? ?? '',
        RoleId.fromWire(json['role'] as String?),
        _mapOf(json['settings']),
      ),
      'role.change' => ChangeRole(
        json['phone_id'] as String? ?? '',
        RoleId.fromWire(json['role'] as String?),
        _mapOf(json['settings']),
      ),
      'role.stop' => StopRole(
        json['phone_id'] as String? ?? '',
        RoleId.fromWire(json['role'] as String?),
      ),
      'role.stop_all' => const StopAll(),
      'deck.put' => SaveDeck(Deck.fromJson(_mapOf(json['deck']))),
      'deck.run' => RunButton(json['id'] as String? ?? '', long: json['long'] as bool? ?? false),
      'presets.put' => SavePresets([
        for (final p in (json['list'] as List<Object?>? ?? const []))
          if (p is Map<String, Object?>) Preset.fromJson(p),
      ]),
      'preset.start' => StartPreset(json['id'] as String? ?? ''),
      'preset.stop' => const StopPreset(),
      'setup.run' => RunSetup(json['id'] as String? ?? ''),
      'setup.undo' => UndoSetup(json['id'] as String? ?? ''),
      'setup.test' => TestSetup(json['id'] as String? ?? ''),
      'volume.set' => SetVolume((json['v'] as num?)?.toDouble() ?? 0),
      'settings.put' => SaveSettings(_mapOf(json['map'])),
      'tell' => Tell(
        json['topic'] as String? ?? '',
        _mapOf(json['v']),
        to: json['to'] as String? ?? '',
      ),
      'quit' => const Quit(),
      _ => UnknownCommand(rawTag: tag, payload: Map<String, Object?>.unmodifiable(json)),
    };
  }
}

final class ShowPairing extends Command {
  const ShowPairing();
  @override
  String get tag => 'pair.show';
  @override
  Map<String, Object?> toJson() => {'t': tag};
  @override
  bool operator ==(Object other) => other is ShowPairing;
  @override
  int get hashCode => tag.hashCode;
}

final class HidePairing extends Command {
  const HidePairing();
  @override
  String get tag => 'pair.hide';
  @override
  Map<String, Object?> toJson() => {'t': tag};
  @override
  bool operator ==(Object other) => other is HidePairing;
  @override
  int get hashCode => tag.hashCode;
}

final class PairWithLink extends Command {
  const PairWithLink(this.link);
  final String link;
  @override
  String get tag => 'pair.link';
  @override
  Map<String, Object?> toJson() => {'t': tag, 'link': link};
  @override
  bool operator ==(Object other) => other is PairWithLink && other.link == link;
  @override
  int get hashCode => link.hashCode;
}

final class PairWithCode extends Command {
  const PairWithCode(this.device, this.code);
  final FoundDevice device;
  final String code;
  @override
  String get tag => 'pair.code';
  @override
  Map<String, Object?> toJson() => {'t': tag, 'device': device.toJson(), 'code': code};
  @override
  bool operator ==(Object other) =>
      other is PairWithCode && other.device == device && other.code == code;
  @override
  int get hashCode => Object.hash(device, code);
}

final class UseDevice extends Command {
  const UseDevice(this.id);
  final String id;
  @override
  String get tag => 'device.use';
  @override
  Map<String, Object?> toJson() => {'t': tag, 'id': id};
  @override
  bool operator ==(Object other) => other is UseDevice && other.id == id;
  @override
  int get hashCode => id.hashCode;
}

final class RenameDevice extends Command {
  const RenameDevice(this.id, this.name);
  final String id;
  final String name;
  @override
  String get tag => 'device.rename';
  @override
  Map<String, Object?> toJson() => {'t': tag, 'id': id, 'name': name};
  @override
  bool operator ==(Object other) => other is RenameDevice && other.id == id && other.name == name;
  @override
  int get hashCode => Object.hash(id, name);
}

final class ForgetDevice extends Command {
  const ForgetDevice(this.id);
  final String id;
  @override
  String get tag => 'device.forget';
  @override
  Map<String, Object?> toJson() => {'t': tag, 'id': id};
  @override
  bool operator ==(Object other) => other is ForgetDevice && other.id == id;
  @override
  int get hashCode => id.hashCode;
}

final class RingDevice extends Command {
  const RingDevice(this.id);
  final String id;
  @override
  String get tag => 'device.ring';
  @override
  Map<String, Object?> toJson() => {'t': tag, 'id': id};
  @override
  bool operator ==(Object other) => other is RingDevice && other.id == id;
  @override
  int get hashCode => id.hashCode;
}

final class StartRole extends Command {
  const StartRole(this.phoneId, this.role, [this.settings = const {}]);
  final String phoneId;
  final RoleId role;
  final Map<String, Object?> settings;
  @override
  String get tag => 'role.start';
  @override
  Map<String, Object?> toJson() => {
    't': tag,
    'phone_id': phoneId,
    'role': role.wire,
    'settings': settings,
  };
  @override
  bool operator ==(Object other) =>
      other is StartRole &&
      other.phoneId == phoneId &&
      other.role == role &&
      _eqMap(other.settings, settings);
  @override
  int get hashCode => Object.hash(phoneId, role, settings.length);
}

final class ChangeRole extends Command {
  const ChangeRole(this.phoneId, this.role, this.settings);
  final String phoneId;
  final RoleId role;
  final Map<String, Object?> settings;
  @override
  String get tag => 'role.change';
  @override
  Map<String, Object?> toJson() => {
    't': tag,
    'phone_id': phoneId,
    'role': role.wire,
    'settings': settings,
  };
  @override
  bool operator ==(Object other) =>
      other is ChangeRole &&
      other.phoneId == phoneId &&
      other.role == role &&
      _eqMap(other.settings, settings);
  @override
  int get hashCode => Object.hash(phoneId, role, settings.length);
}

final class StopRole extends Command {
  const StopRole(this.phoneId, this.role);
  final String phoneId;
  final RoleId role;
  @override
  String get tag => 'role.stop';
  @override
  Map<String, Object?> toJson() => {'t': tag, 'phone_id': phoneId, 'role': role.wire};
  @override
  bool operator ==(Object other) =>
      other is StopRole && other.phoneId == phoneId && other.role == role;
  @override
  int get hashCode => Object.hash(phoneId, role);
}

final class StopAll extends Command {
  const StopAll();
  @override
  String get tag => 'role.stop_all';
  @override
  Map<String, Object?> toJson() => {'t': tag};
  @override
  bool operator ==(Object other) => other is StopAll;
  @override
  int get hashCode => tag.hashCode;
}

final class SaveDeck extends Command {
  const SaveDeck(this.deck);
  final Deck deck;
  @override
  String get tag => 'deck.put';
  @override
  Map<String, Object?> toJson() => {'t': tag, 'deck': deck.toJson()};
  @override
  bool operator ==(Object other) => other is SaveDeck && other.deck == deck;
  @override
  int get hashCode => deck.hashCode;
}

final class RunButton extends Command {
  const RunButton(this.id, {this.long = false});
  final String id;
  final bool long;
  @override
  String get tag => 'deck.run';
  @override
  Map<String, Object?> toJson() => {'t': tag, 'id': id, 'long': long};
  @override
  bool operator ==(Object other) => other is RunButton && other.id == id && other.long == long;
  @override
  int get hashCode => Object.hash(id, long);
}

final class SavePresets extends Command {
  const SavePresets(this.list);
  final List<Preset> list;
  @override
  String get tag => 'presets.put';
  @override
  Map<String, Object?> toJson() => {
    't': tag,
    'list': [for (final p in list) p.toJson()],
  };
  @override
  bool operator ==(Object other) => other is SavePresets && listEquals(other.list, list);
  @override
  int get hashCode => Object.hashAll(list);
}

final class StartPreset extends Command {
  const StartPreset(this.id);
  final String id;
  @override
  String get tag => 'preset.start';
  @override
  Map<String, Object?> toJson() => {'t': tag, 'id': id};
  @override
  bool operator ==(Object other) => other is StartPreset && other.id == id;
  @override
  int get hashCode => id.hashCode;
}

final class StopPreset extends Command {
  const StopPreset();
  @override
  String get tag => 'preset.stop';
  @override
  Map<String, Object?> toJson() => {'t': tag};
  @override
  bool operator ==(Object other) => other is StopPreset;
  @override
  int get hashCode => tag.hashCode;
}

final class RunSetup extends Command {
  const RunSetup(this.id);
  final String id;
  @override
  String get tag => 'setup.run';
  @override
  Map<String, Object?> toJson() => {'t': tag, 'id': id};
  @override
  bool operator ==(Object other) => other is RunSetup && other.id == id;
  @override
  int get hashCode => id.hashCode;
}

final class UndoSetup extends Command {
  const UndoSetup(this.id);
  final String id;
  @override
  String get tag => 'setup.undo';
  @override
  Map<String, Object?> toJson() => {'t': tag, 'id': id};
  @override
  bool operator ==(Object other) => other is UndoSetup && other.id == id;
  @override
  int get hashCode => id.hashCode;
}

final class TestSetup extends Command {
  const TestSetup(this.id);
  final String id;
  @override
  String get tag => 'setup.test';
  @override
  Map<String, Object?> toJson() => {'t': tag, 'id': id};
  @override
  bool operator ==(Object other) => other is TestSetup && other.id == id;
  @override
  int get hashCode => id.hashCode;
}

final class SetVolume extends Command {
  const SetVolume(this.v);
  final double v;
  @override
  String get tag => 'volume.set';
  @override
  Map<String, Object?> toJson() => {'t': tag, 'v': v};
  @override
  bool operator ==(Object other) => other is SetVolume && other.v == v;
  @override
  int get hashCode => v.hashCode;
}

final class SaveSettings extends Command {
  const SaveSettings(this.map);
  final Map<String, Object?> map;
  @override
  String get tag => 'settings.put';
  @override
  Map<String, Object?> toJson() => {'t': tag, 'map': map};
  @override
  bool operator ==(Object other) => other is SaveSettings && _eqMap(other.map, map);
  @override
  int get hashCode => map.length.hashCode;
}

/// A message for one feature. See `lib/core/talk.dart`, which screens use.
final class Tell extends Command {
  const Tell(this.topic, this.v, {this.to = ''});

  /// Empty: on a phone the active computer, on a computer its own engine.
  final String to;
  final String topic;
  final Map<String, Object?> v;
  @override
  String get tag => 'tell';
  @override
  Map<String, Object?> toJson() => {'t': tag, 'to': to, 'topic': topic, 'v': v};
  @override
  bool operator ==(Object other) =>
      other is Tell && other.to == to && other.topic == topic && _eqMap(other.v, v);
  @override
  int get hashCode => Object.hash(to, topic, v.length);
}

final class Quit extends Command {
  const Quit();
  @override
  String get tag => 'quit';
  @override
  Map<String, Object?> toJson() => {'t': tag};
  @override
  bool operator ==(Object other) => other is Quit;
  @override
  int get hashCode => tag.hashCode;
}

final class UnknownCommand extends Command {
  const UnknownCommand({required this.rawTag, required this.payload});
  final String rawTag;
  final Map<String, Object?> payload;
  @override
  String get tag => rawTag;
  @override
  Map<String, Object?> toJson() => Map<String, Object?>.of(payload);
  @override
  bool operator ==(Object other) =>
      other is UnknownCommand && other.rawTag == rawTag && _eqMap(other.payload, payload);
  @override
  int get hashCode => Object.hash(rawTag, payload.length);
}

Map<String, Object?> _mapOf(Object? v) {
  if (v is Map<String, Object?>) return v;
  if (v is Map) return {for (final e in v.entries) e.key.toString(): e.value};
  return const {};
}

bool _eqMap(Map<String, Object?> a, Map<String, Object?> b) {
  if (a.length != b.length) return false;
  for (final k in a.keys) {
    if (!b.containsKey(k)) return false;
    final av = a[k];
    final bv = b[k];
    if (av is Map<String, Object?> && bv is Map<String, Object?>) {
      if (!_eqMap(av, bv)) return false;
    } else if (av is List && bv is List) {
      if (!listEquals(av, bv)) return false;
    } else if (av is num && bv is num) {
      if (av.toDouble() != bv.toDouble()) return false;
    } else if (av != bv) {
      return false;
    }
  }
  return true;
}
