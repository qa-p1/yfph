import 'dart:convert';

import 'package:flutter/foundation.dart';
import 'package:yfph/core/failure.dart';
export 'package:yfph/core/failure.dart';

enum DeviceKind {
  windows('windows'),
  macos('macos'),
  linux('linux'),
  android('android'),
  ios('ios');

  const DeviceKind(this.wire);
  final String wire;

  bool get isPhone => this == DeviceKind.android || this == DeviceKind.ios;
  bool get isComputer => !isPhone;

  static DeviceKind fromWire(String? v) =>
      values.firstWhere((e) => e.wire == v, orElse: () => DeviceKind.linux);
}

enum LinkStatus {
  off('off'),
  searching('searching'),
  connecting('connecting'),
  connected('connected'),
  reconnecting('reconnecting');

  const LinkStatus(this.wire);
  final String wire;

  static LinkStatus fromWire(String? v) =>
      values.firstWhere((e) => e.wire == v, orElse: () => LinkStatus.off);
}

enum RoleId {
  camera('camera'),
  mic('mic'),
  touchpad('touchpad'),
  keyboard('keyboard'),
  media('media'),
  deck('deck'),
  slides('slides'),
  gamepad('gamepad'),
  pcSound('pc_sound'),
  phoneSound('phone_sound'),
  phoneScreen('phone_screen'),
  party('party'),
  screen('screen'),
  remote('remote'),
  stream('stream'),
  draw('draw'),
  wall('wall'),
  watch('watch'),
  scan('scan'),
  shoot('shoot'),
  avatar('avatar'),
  dictate('dictate'),
  pads('pads'),
  access('access');

  const RoleId(this.wire);
  final String wire;

  static RoleId? tryFromWire(String? v) {
    for (final r in values) {
      if (r.wire == v) return r;
    }
    return null;
  }

  static RoleId fromWire(String? v) => tryFromWire(v) ?? RoleId.camera;
}

enum RoleRun {
  off('off'),
  starting('starting'),
  on('on'),
  paused('paused'),
  failed('failed');

  const RoleRun(this.wire);
  final String wire;

  static RoleRun fromWire(String? v) =>
      values.firstWhere((e) => e.wire == v, orElse: () => RoleRun.off);
}

enum SetupState {
  ok('ok'),
  needed('needed'),
  broken('broken');

  const SetupState(this.wire);
  final String wire;

  static SetupState fromWire(String? v) =>
      values.firstWhere((e) => e.wire == v, orElse: () => SetupState.needed);
}

enum MouseButton {
  left('left'),
  right('right'),
  middle('middle');

  const MouseButton(this.wire);
  final String wire;

  static MouseButton fromWire(String? v) =>
      values.firstWhere((e) => e.wire == v, orElse: () => MouseButton.left);
}

enum MediaKey {
  play('play'),
  next('next'),
  prev('prev'),
  mute('mute'),
  up('up'),
  down('down');

  const MediaKey(this.wire);
  final String wire;

  static MediaKey fromWire(String? v) =>
      values.firstWhere((e) => e.wire == v, orElse: () => MediaKey.play);
}

enum ByeReason {
  closing('closing'),
  forgotten('forgotten'),
  switched('switched');

  const ByeReason(this.wire);
  final String wire;

  static ByeReason fromWire(String? v) =>
      values.firstWhere((e) => e.wire == v, orElse: () => ByeReason.closing);
}

@immutable
class Device {
  const Device({
    required this.id,
    required this.name,
    required this.kind,
    this.link = LinkStatus.off,
    this.active = false,
    this.battery,
    this.charging = false,
    this.hot = false,
    this.pingMs,
    this.via,
    this.can = const {},
    this.lastSeen,
  });

  factory Device.fromJson(Map<String, Object?> json) => Device(
    id: json['id'] as String? ?? '',
    name: json['name'] as String? ?? '',
    kind: DeviceKind.fromWire(json['kind'] as String?),
    link: LinkStatus.fromWire(json['link'] as String?),
    active: json['active'] as bool? ?? false,
    battery: (json['battery'] as num?)?.toInt(),
    charging: json['charging'] as bool? ?? false,
    hot: json['hot'] as bool? ?? false,
    pingMs: (json['ping_ms'] as num?)?.toInt(),
    via: json['via'] as String?,
    can: {
      for (final r in (json['can'] as List<Object?>? ?? const []))
        ?RoleId.tryFromWire(r as String?),
    },
    lastSeen: json['last_seen'] is String ? DateTime.tryParse(json['last_seen'] as String) : null,
  );

  final String id;
  final String name;
  final DeviceKind kind;
  final LinkStatus link;
  final bool active;
  final int? battery;
  final bool charging;
  final bool hot;
  final int? pingMs;
  final String? via;
  final Set<RoleId> can;
  final DateTime? lastSeen;

  Device copyWith({
    String? id,
    String? name,
    DeviceKind? kind,
    LinkStatus? link,
    bool? active,
    int? battery,
    bool clearBattery = false,
    bool? charging,
    bool? hot,
    int? pingMs,
    bool clearPingMs = false,
    String? via,
    bool clearVia = false,
    Set<RoleId>? can,
    DateTime? lastSeen,
    bool clearLastSeen = false,
  }) => Device(
    id: id ?? this.id,
    name: name ?? this.name,
    kind: kind ?? this.kind,
    link: link ?? this.link,
    active: active ?? this.active,
    battery: clearBattery ? null : (battery ?? this.battery),
    charging: charging ?? this.charging,
    hot: hot ?? this.hot,
    pingMs: clearPingMs ? null : (pingMs ?? this.pingMs),
    via: clearVia ? null : (via ?? this.via),
    can: can ?? this.can,
    lastSeen: clearLastSeen ? null : (lastSeen ?? this.lastSeen),
  );

  Map<String, Object?> toJson() => {
    'id': id,
    'name': name,
    'kind': kind.wire,
    'link': link.wire,
    'active': active,
    if (battery != null) 'battery': battery,
    'charging': charging,
    'hot': hot,
    if (pingMs != null) 'ping_ms': pingMs,
    if (via != null) 'via': via,
    'can': [for (final r in can) r.wire],
    if (lastSeen != null) 'last_seen': lastSeen!.toUtc().toIso8601String(),
  };

  @override
  bool operator ==(Object other) =>
      other is Device &&
      other.id == id &&
      other.name == name &&
      other.kind == kind &&
      other.link == link &&
      other.active == active &&
      other.battery == battery &&
      other.charging == charging &&
      other.hot == hot &&
      other.pingMs == pingMs &&
      other.via == via &&
      setEquals(other.can, can) &&
      other.lastSeen == lastSeen;

  @override
  int get hashCode => Object.hash(
    id,
    name,
    kind,
    link,
    active,
    battery,
    charging,
    hot,
    pingMs,
    via,
    Object.hashAllUnordered(can),
    lastSeen,
  );
}

@immutable
class FoundDevice {
  const FoundDevice({
    required this.id,
    required this.name,
    required this.kind,
    required this.addresses,
    required this.port,
    this.session,
  });

  factory FoundDevice.fromJson(Map<String, Object?> json) => FoundDevice(
    id: json['id'] as String? ?? '',
    name: json['name'] as String? ?? '',
    kind: DeviceKind.fromWire(json['kind'] as String?),
    addresses: [for (final a in (json['addresses'] as List<Object?>? ?? const [])) a.toString()],
    port: (json['port'] as num?)?.toInt() ?? 47110,
    session: json['session'] as String?,
  );

  final String id;
  final String name;
  final DeviceKind kind;
  final List<String> addresses;
  final int port;
  final String? session;

  FoundDevice copyWith({
    String? id,
    String? name,
    DeviceKind? kind,
    List<String>? addresses,
    int? port,
    String? session,
    bool clearSession = false,
  }) => FoundDevice(
    id: id ?? this.id,
    name: name ?? this.name,
    kind: kind ?? this.kind,
    addresses: addresses ?? this.addresses,
    port: port ?? this.port,
    session: clearSession ? null : (session ?? this.session),
  );

  Map<String, Object?> toJson() => {
    'id': id,
    'name': name,
    'kind': kind.wire,
    'addresses': addresses,
    'port': port,
    if (session != null) 'session': session,
  };

  @override
  bool operator ==(Object other) =>
      other is FoundDevice &&
      other.id == id &&
      other.name == name &&
      other.kind == kind &&
      listEquals(other.addresses, addresses) &&
      other.port == port &&
      other.session == session;

  @override
  int get hashCode => Object.hash(id, name, kind, Object.hashAll(addresses), port, session);
}

@immutable
class RoleStatus {
  const RoleStatus({required this.run, this.settings = const {}, this.usedBy, this.problem});

  factory RoleStatus.fromJson(Map<String, Object?> json) => RoleStatus(
    run: RoleRun.fromWire(json['run'] as String?),
    settings: _mapOf(json['settings']),
    usedBy: json['used_by'] as String?,
    problem: json['problem'] is Map<String, Object?>
        ? AppFailure.fromJson(json['problem'] as Map<String, Object?>)
        : null,
  );

  final RoleRun run;
  final Map<String, Object?> settings;
  final String? usedBy;
  final AppFailure? problem;

  RoleStatus copyWith({
    RoleRun? run,
    Map<String, Object?>? settings,
    String? usedBy,
    bool clearUsedBy = false,
    AppFailure? problem,
    bool clearProblem = false,
  }) => RoleStatus(
    run: run ?? this.run,
    settings: settings ?? this.settings,
    usedBy: clearUsedBy ? null : (usedBy ?? this.usedBy),
    problem: clearProblem ? null : (problem ?? this.problem),
  );

  Map<String, Object?> toJson() => {
    'run': run.wire,
    'settings': settings,
    if (usedBy != null) 'used_by': usedBy,
    if (problem != null) 'problem': problem!.toJson(),
  };

  @override
  bool operator ==(Object other) =>
      other is RoleStatus &&
      other.run == run &&
      _deepEquals(other.settings, settings) &&
      other.usedBy == usedBy &&
      other.problem == problem;

  @override
  int get hashCode => Object.hash(run, _deepHash(settings), usedBy, problem);
}

@immutable
class PairOffer {
  const PairOffer({required this.link, required this.code, required this.expires});

  factory PairOffer.fromJson(Map<String, Object?> json) => PairOffer(
    link: json['link'] as String? ?? '',
    code: json['code'] as String? ?? '',
    expires:
        DateTime.tryParse(json['expires'] as String? ?? '') ??
        DateTime.fromMillisecondsSinceEpoch(0, isUtc: true),
  );

  final String link;
  final String code;
  final DateTime expires;

  PairOffer copyWith({String? link, String? code, DateTime? expires}) =>
      PairOffer(link: link ?? this.link, code: code ?? this.code, expires: expires ?? this.expires);

  Map<String, Object?> toJson() => {
    'link': link,
    'code': code,
    'expires': expires.toUtc().toIso8601String(),
  };

  @override
  bool operator ==(Object other) =>
      other is PairOffer && other.link == link && other.code == code && other.expires == expires;

  @override
  int get hashCode => Object.hash(link, code, expires);
}

@immutable
class SetupItem {
  const SetupItem({required this.id, required this.state, required this.title, required this.why});

  factory SetupItem.fromJson(Map<String, Object?> json) => SetupItem(
    id: json['id'] as String? ?? '',
    state: SetupState.fromWire(json['state'] as String?),
    title: json['title'] as String? ?? '',
    why: json['why'] as String? ?? '',
  );

  final String id;
  final SetupState state;
  final String title;
  final String why;

  SetupItem copyWith({String? id, SetupState? state, String? title, String? why}) => SetupItem(
    id: id ?? this.id,
    state: state ?? this.state,
    title: title ?? this.title,
    why: why ?? this.why,
  );

  Map<String, Object?> toJson() => {'id': id, 'state': state.wire, 'title': title, 'why': why};

  @override
  bool operator ==(Object other) =>
      other is SetupItem &&
      other.id == id &&
      other.state == state &&
      other.title == title &&
      other.why == why;

  @override
  int get hashCode => Object.hash(id, state, title, why);
}

@immutable
class ComputerInfo {
  const ComputerInfo({this.frontApp, this.frontAppName, this.volume = 0.5, this.muted = false});

  factory ComputerInfo.fromJson(Map<String, Object?> json) => ComputerInfo(
    frontApp: json['front_app'] as String?,
    frontAppName: json['front_app_name'] as String?,
    volume: (json['volume'] as num?)?.toDouble() ?? 0.5,
    muted: json['muted'] as bool? ?? false,
  );

  final String? frontApp;
  final String? frontAppName;
  final double volume;
  final bool muted;

  ComputerInfo copyWith({
    String? frontApp,
    bool clearFrontApp = false,
    String? frontAppName,
    bool clearFrontAppName = false,
    double? volume,
    bool? muted,
  }) => ComputerInfo(
    frontApp: clearFrontApp ? null : (frontApp ?? this.frontApp),
    frontAppName: clearFrontAppName ? null : (frontAppName ?? this.frontAppName),
    volume: volume ?? this.volume,
    muted: muted ?? this.muted,
  );

  Map<String, Object?> toJson() => {
    if (frontApp != null) 'front_app': frontApp,
    if (frontAppName != null) 'front_app_name': frontAppName,
    'volume': volume,
    'muted': muted,
  };

  @override
  bool operator ==(Object other) =>
      other is ComputerInfo &&
      other.frontApp == frontApp &&
      other.frontAppName == frontAppName &&
      other.volume == volume &&
      other.muted == muted;

  @override
  int get hashCode => Object.hash(frontApp, frontAppName, volume, muted);
}

@immutable
class DeckFace {
  const DeckFace({required this.label, required this.icon, this.picture, required this.color});

  factory DeckFace.fromJson(Map<String, Object?> json) => DeckFace(
    label: json['label'] as String? ?? '',
    icon: json['icon'] as String? ?? 'star',
    picture: json['picture'] as String?,
    color: json['color'] as String? ?? 'cobalt',
  );

  final String label;
  final String icon;
  final String? picture;
  final String color;

  DeckFace copyWith({
    String? label,
    String? icon,
    String? picture,
    bool clearPicture = false,
    String? color,
  }) => DeckFace(
    label: label ?? this.label,
    icon: icon ?? this.icon,
    picture: clearPicture ? null : (picture ?? this.picture),
    color: color ?? this.color,
  );

  Map<String, Object?> toJson() => {
    'label': label,
    'icon': icon,
    if (picture != null) 'picture': picture,
    'color': color,
  };

  @override
  bool operator ==(Object other) =>
      other is DeckFace &&
      other.label == label &&
      other.icon == icon &&
      other.picture == picture &&
      other.color == color;

  @override
  int get hashCode => Object.hash(label, icon, picture, color);
}

@immutable
class DeckStep {
  const DeckStep({required this.kind, this.args = const {}});

  factory DeckStep.fromJson(Map<String, Object?> json) =>
      DeckStep(kind: json['kind'] as String? ?? '', args: _mapOf(json['args']));

  final String kind;
  final Map<String, Object?> args;

  DeckStep copyWith({String? kind, Map<String, Object?>? args}) =>
      DeckStep(kind: kind ?? this.kind, args: args ?? this.args);

  Map<String, Object?> toJson() => {'kind': kind, 'args': args};

  @override
  bool operator ==(Object other) =>
      other is DeckStep && other.kind == kind && _deepEquals(other.args, args);

  @override
  int get hashCode => Object.hash(kind, _deepHash(args));
}

@immutable
class DeckButton {
  const DeckButton({
    required this.id,
    required this.label,
    required this.icon,
    this.picture,
    required this.color,
    this.alt,
    this.tap = const [],
    this.hold = const [],
    this.folder,
    this.slider = false,
    this.scriptAllowed = false,
  });

  factory DeckButton.fromJson(Map<String, Object?> json) => DeckButton(
    id: json['id'] as String? ?? '',
    label: json['label'] as String? ?? '',
    icon: json['icon'] as String? ?? 'star',
    picture: json['picture'] as String?,
    color: json['color'] as String? ?? 'night',
    alt: json['alt'] is Map<String, Object?>
        ? DeckFace.fromJson(json['alt'] as Map<String, Object?>)
        : null,
    tap: [
      for (final s in (json['tap'] as List<Object?>? ?? const []))
        if (s is Map<String, Object?>) DeckStep.fromJson(s),
    ],
    hold: [
      for (final s in (json['hold'] as List<Object?>? ?? const []))
        if (s is Map<String, Object?>) DeckStep.fromJson(s),
    ],
    folder: json['folder'] is List<Object?>
        ? [
            for (final b in (json['folder'] as List<Object?>))
              if (b is Map<String, Object?>) DeckButton.fromJson(b),
          ]
        : null,
    slider: json['slider'] as bool? ?? false,
    scriptAllowed: json['script_allowed'] as bool? ?? false,
  );

  final String id;
  final String label;
  final String icon;
  final String? picture;
  final String color;
  final DeckFace? alt;
  final List<DeckStep> tap;
  final List<DeckStep> hold;
  final List<DeckButton>? folder;
  final bool slider;
  final bool scriptAllowed;

  DeckButton copyWith({
    String? id,
    String? label,
    String? icon,
    String? picture,
    bool clearPicture = false,
    String? color,
    DeckFace? alt,
    bool clearAlt = false,
    List<DeckStep>? tap,
    List<DeckStep>? hold,
    List<DeckButton>? folder,
    bool clearFolder = false,
    bool? slider,
    bool? scriptAllowed,
  }) => DeckButton(
    id: id ?? this.id,
    label: label ?? this.label,
    icon: icon ?? this.icon,
    picture: clearPicture ? null : (picture ?? this.picture),
    color: color ?? this.color,
    alt: clearAlt ? null : (alt ?? this.alt),
    tap: tap ?? this.tap,
    hold: hold ?? this.hold,
    folder: clearFolder ? null : (folder ?? this.folder),
    slider: slider ?? this.slider,
    scriptAllowed: scriptAllowed ?? this.scriptAllowed,
  );

  Map<String, Object?> toJson() => {
    'id': id,
    'label': label,
    'icon': icon,
    if (picture != null) 'picture': picture,
    'color': color,
    if (alt != null) 'alt': alt!.toJson(),
    'tap': [for (final s in tap) s.toJson()],
    'hold': [for (final s in hold) s.toJson()],
    if (folder != null) 'folder': [for (final b in folder!) b.toJson()],
    'slider': slider,
    'script_allowed': scriptAllowed,
  };

  @override
  bool operator ==(Object other) =>
      other is DeckButton &&
      other.id == id &&
      other.label == label &&
      other.icon == icon &&
      other.picture == picture &&
      other.color == color &&
      other.alt == alt &&
      listEquals(other.tap, tap) &&
      listEquals(other.hold, hold) &&
      listEquals(other.folder, folder) &&
      other.slider == slider &&
      other.scriptAllowed == scriptAllowed;

  @override
  int get hashCode => Object.hash(
    id,
    label,
    icon,
    picture,
    color,
    alt,
    Object.hashAll(tap),
    Object.hashAll(hold),
    folder == null ? null : Object.hashAll(folder!),
    slider,
    scriptAllowed,
  );
}

@immutable
class DeckPage {
  const DeckPage({required this.id, required this.name, this.app, this.buttons = const []});

  factory DeckPage.fromJson(Map<String, Object?> json) => DeckPage(
    id: json['id'] as String? ?? '',
    name: json['name'] as String? ?? '',
    app: json['app'] as String?,
    buttons: [
      for (final b in (json['buttons'] as List<Object?>? ?? const []))
        if (b is Map<String, Object?>) DeckButton.fromJson(b),
    ],
  );

  final String id;
  final String name;
  final String? app;
  final List<DeckButton> buttons;

  DeckPage copyWith({
    String? id,
    String? name,
    String? app,
    bool clearApp = false,
    List<DeckButton>? buttons,
  }) => DeckPage(
    id: id ?? this.id,
    name: name ?? this.name,
    app: clearApp ? null : (app ?? this.app),
    buttons: buttons ?? this.buttons,
  );

  Map<String, Object?> toJson() => {
    'id': id,
    'name': name,
    if (app != null) 'app': app,
    'buttons': [for (final b in buttons) b.toJson()],
  };

  @override
  bool operator ==(Object other) =>
      other is DeckPage &&
      other.id == id &&
      other.name == name &&
      other.app == app &&
      listEquals(other.buttons, buttons);

  @override
  int get hashCode => Object.hash(id, name, app, Object.hashAll(buttons));
}

@immutable
class Deck {
  const Deck({this.rev = 0, this.pages = const [], this.followApp = true});

  factory Deck.fromJson(Map<String, Object?> json) => Deck(
    rev: (json['rev'] as num?)?.toInt() ?? 0,
    pages: [
      for (final p in (json['pages'] as List<Object?>? ?? const []))
        if (p is Map<String, Object?>) DeckPage.fromJson(p),
    ],
    followApp: json['follow_app'] as bool? ?? true,
  );

  final int rev;
  final List<DeckPage> pages;
  final bool followApp;

  Deck copyWith({int? rev, List<DeckPage>? pages, bool? followApp}) => Deck(
    rev: rev ?? this.rev,
    pages: pages ?? this.pages,
    followApp: followApp ?? this.followApp,
  );

  Map<String, Object?> toJson() => {
    'rev': rev,
    'pages': [for (final p in pages) p.toJson()],
    'follow_app': followApp,
  };

  @override
  bool operator ==(Object other) =>
      other is Deck &&
      other.rev == rev &&
      listEquals(other.pages, pages) &&
      other.followApp == followApp;

  @override
  int get hashCode => Object.hash(rev, Object.hashAll(pages), followApp);
}

@immutable
class PresetRole {
  const PresetRole({required this.role, this.settings = const {}});

  factory PresetRole.fromJson(Map<String, Object?> json) => PresetRole(
    role: RoleId.fromWire(json['role'] as String?),
    settings: _mapOf(json['settings']),
  );

  final RoleId role;
  final Map<String, Object?> settings;

  PresetRole copyWith({RoleId? role, Map<String, Object?>? settings}) =>
      PresetRole(role: role ?? this.role, settings: settings ?? this.settings);

  Map<String, Object?> toJson() => {'role': role.wire, 'settings': settings};

  @override
  bool operator ==(Object other) =>
      other is PresetRole && other.role == role && _deepEquals(other.settings, settings);

  @override
  int get hashCode => Object.hash(role, _deepHash(settings));
}

@immutable
class Preset {
  const Preset({
    required this.id,
    required this.name,
    required this.icon,
    required this.color,
    this.builtIn = false,
    this.roles = const [],
    this.nfc,
  });

  factory Preset.fromJson(Map<String, Object?> json) => Preset(
    id: json['id'] as String? ?? '',
    name: json['name'] as String? ?? '',
    icon: json['icon'] as String? ?? 'sparkle',
    color: json['color'] as String? ?? 'cobalt',
    builtIn: json['built_in'] as bool? ?? false,
    roles: [
      for (final r in (json['roles'] as List<Object?>? ?? const []))
        if (r is Map<String, Object?>) PresetRole.fromJson(r),
    ],
    nfc: json['nfc'] as String?,
  );

  final String id;
  final String name;
  final String icon;
  final String color;
  final bool builtIn;
  final List<PresetRole> roles;
  final String? nfc;

  Preset copyWith({
    String? id,
    String? name,
    String? icon,
    String? color,
    bool? builtIn,
    List<PresetRole>? roles,
    String? nfc,
    bool clearNfc = false,
  }) => Preset(
    id: id ?? this.id,
    name: name ?? this.name,
    icon: icon ?? this.icon,
    color: color ?? this.color,
    builtIn: builtIn ?? this.builtIn,
    roles: roles ?? this.roles,
    nfc: clearNfc ? null : (nfc ?? this.nfc),
  );

  Map<String, Object?> toJson() => {
    'id': id,
    'name': name,
    'icon': icon,
    'color': color,
    'built_in': builtIn,
    'roles': [for (final r in roles) r.toJson()],
    if (nfc != null) 'nfc': nfc,
  };

  @override
  bool operator ==(Object other) =>
      other is Preset &&
      other.id == id &&
      other.name == name &&
      other.icon == icon &&
      other.color == color &&
      other.builtIn == builtIn &&
      listEquals(other.roles, roles) &&
      other.nfc == nfc;

  @override
  int get hashCode => Object.hash(id, name, icon, color, builtIn, Object.hashAll(roles), nfc);
}

@immutable
class CoreState {
  const CoreState({
    required this.me,
    this.devices = const [],
    this.found = const [],
    this.offer,
    this.roles = const {},
    this.deck = const Deck(),
    this.presets = const [],
    this.runningPreset,
    this.computer,
    this.setup = const [],
    this.settings = const {},
    this.problem,
  });

  factory CoreState.fromJson(Map<String, Object?> json) {
    final rolesMap = <String, Map<RoleId, RoleStatus>>{};
    final rawRoles = json['roles'];
    if (rawRoles is Map<String, Object?>) {
      for (final entry in rawRoles.entries) {
        if (entry.value is Map<String, Object?>) {
          final inner = <RoleId, RoleStatus>{};
          for (final r in (entry.value as Map<String, Object?>).entries) {
            final roleId = RoleId.tryFromWire(r.key);
            if (roleId != null && r.value is Map<String, Object?>) {
              inner[roleId] = RoleStatus.fromJson(r.value as Map<String, Object?>);
            }
          }
          rolesMap[entry.key] = inner;
        }
      }
    }
    return CoreState(
      me: Device.fromJson(_mapOf(json['me'])),
      devices: [
        for (final d in (json['devices'] as List<Object?>? ?? const []))
          if (d is Map<String, Object?>) Device.fromJson(d),
      ],
      found: [
        for (final f in (json['found'] as List<Object?>? ?? const []))
          if (f is Map<String, Object?>) FoundDevice.fromJson(f),
      ],
      offer: json['offer'] is Map<String, Object?>
          ? PairOffer.fromJson(json['offer'] as Map<String, Object?>)
          : null,
      roles: rolesMap,
      deck: json['deck'] is Map<String, Object?>
          ? Deck.fromJson(json['deck'] as Map<String, Object?>)
          : const Deck(),
      presets: [
        for (final p in (json['presets'] as List<Object?>? ?? const []))
          if (p is Map<String, Object?>) Preset.fromJson(p),
      ],
      runningPreset: json['running_preset'] as String?,
      computer: json['computer'] is Map<String, Object?>
          ? ComputerInfo.fromJson(json['computer'] as Map<String, Object?>)
          : null,
      setup: [
        for (final s in (json['setup'] as List<Object?>? ?? const []))
          if (s is Map<String, Object?>) SetupItem.fromJson(s),
      ],
      settings: _mapOf(json['settings']),
      problem: json['problem'] is Map<String, Object?>
          ? AppFailure.fromJson(json['problem'] as Map<String, Object?>)
          : null,
    );
  }

  final Device me;
  final List<Device> devices;
  final List<FoundDevice> found;
  final PairOffer? offer;
  final Map<String, Map<RoleId, RoleStatus>> roles;
  final Deck deck;
  final List<Preset> presets;
  final String? runningPreset;
  final ComputerInfo? computer;
  final List<SetupItem> setup;

  /// Everything the pages remember, by name.
  final Map<String, Object?> settings;
  final AppFailure? problem;

  bool get anyRoleLive => roles.values.any(
    (m) => m.values.any((s) => s.run == RoleRun.on || s.run == RoleRun.starting),
  );

  CoreState copyWith({
    Device? me,
    List<Device>? devices,
    List<FoundDevice>? found,
    PairOffer? offer,
    bool clearOffer = false,
    Map<String, Map<RoleId, RoleStatus>>? roles,
    Deck? deck,
    List<Preset>? presets,
    String? runningPreset,
    bool clearRunningPreset = false,
    ComputerInfo? computer,
    bool clearComputer = false,
    List<SetupItem>? setup,
    Map<String, Object?>? settings,
    AppFailure? problem,
    bool clearProblem = false,
  }) => CoreState(
    me: me ?? this.me,
    devices: devices ?? this.devices,
    found: found ?? this.found,
    offer: clearOffer ? null : (offer ?? this.offer),
    roles: roles ?? this.roles,
    deck: deck ?? this.deck,
    presets: presets ?? this.presets,
    runningPreset: clearRunningPreset ? null : (runningPreset ?? this.runningPreset),
    computer: clearComputer ? null : (computer ?? this.computer),
    setup: setup ?? this.setup,
    settings: settings ?? this.settings,
    problem: clearProblem ? null : (problem ?? this.problem),
  );

  Map<String, Object?> toJson() => {
    'me': me.toJson(),
    'devices': [for (final d in devices) d.toJson()],
    'found': [for (final f in found) f.toJson()],
    if (offer != null) 'offer': offer!.toJson(),
    'roles': {
      for (final e in roles.entries)
        e.key: {for (final r in e.value.entries) r.key.wire: r.value.toJson()},
    },
    'deck': deck.toJson(),
    'presets': [for (final p in presets) p.toJson()],
    if (runningPreset != null) 'running_preset': runningPreset,
    if (computer != null) 'computer': computer!.toJson(),
    'setup': [for (final s in setup) s.toJson()],
    if (settings.isNotEmpty) 'settings': settings,
    if (problem != null) 'problem': problem!.toJson(),
  };

  @override
  bool operator ==(Object other) {
    if (other is! CoreState) return false;
    if (other.me != me ||
        !listEquals(other.devices, devices) ||
        !listEquals(other.found, found) ||
        other.offer != offer ||
        other.deck != deck ||
        !listEquals(other.presets, presets) ||
        other.runningPreset != runningPreset ||
        other.computer != computer ||
        !listEquals(other.setup, setup) ||
        jsonEncode(other.settings) != jsonEncode(settings) ||
        other.problem != problem ||
        other.roles.length != roles.length) {
      return false;
    }
    for (final e in roles.entries) {
      final o = other.roles[e.key];
      if (o == null || !mapEquals(o, e.value)) return false;
    }
    return true;
  }

  @override
  int get hashCode => Object.hash(
    me,
    Object.hashAll(devices),
    Object.hashAll(found),
    offer,
    deck,
    Object.hashAll(presets),
    runningPreset,
    computer,
    Object.hashAll(setup),
    settings.length,
    problem,
  );
}

@immutable
class PreviewFrame {
  const PreviewFrame({
    required this.deviceId,
    required this.width,
    required this.height,
    required this.rgba,
  });

  final String deviceId;
  final int width;
  final int height;
  final Uint8List rgba;
}

@immutable
sealed class CoreEvent {
  const CoreEvent();

  factory CoreEvent.fromJson(Map<String, Object?> json) => switch (json['t'] as String?) {
    'toast' => ToastEvent(
      code: json['code'] as String? ?? 'unknown',
      message: json['message'] as String?,
    ),
    'ring' => RingRequest(fromDeviceId: json['from'] as String? ?? ''),
    'keyframe' => KeyframeNeeded(stream: json['s'] as String? ?? 'cam'),
    'rtc' => RtcSignalEvent(
      deviceId: json['device_id'] as String? ?? '',
      message: WireMessage.fromJson(_mapOf(json['msg'])),
    ),
    'told' => ToldEvent(
      from: json['from'] as String? ?? '',
      topic: json['topic'] as String? ?? '',
      v: _mapOf(json['v']),
    ),
    _ => ToastEvent(code: json['t'] as String? ?? 'unknown'),
  };

  Map<String, Object?> toJson();
}

final class ToastEvent extends CoreEvent {
  const ToastEvent({required this.code, this.message});
  final String code;
  final String? message;

  @override
  Map<String, Object?> toJson() => {
    't': 'toast',
    'code': code,
    if (message != null) 'message': message,
  };
}

final class RingRequest extends CoreEvent {
  const RingRequest({required this.fromDeviceId});
  final String fromDeviceId;

  @override
  Map<String, Object?> toJson() => {'t': 'ring', 'from': fromDeviceId};
}

final class KeyframeNeeded extends CoreEvent {
  const KeyframeNeeded({required this.stream});
  final String stream;

  @override
  Map<String, Object?> toJson() => {'t': 'keyframe', 's': stream};
}

final class RtcSignalEvent extends CoreEvent {
  const RtcSignalEvent({required this.deviceId, required this.message});
  final String deviceId;
  final WireMessage message;

  @override
  Map<String, Object?> toJson() => {'t': 'rtc', 'device_id': deviceId, 'msg': message.toJson()};
}

/// News from one feature, like the numbers of the PC monitor. See `lib/core/talk.dart`.
final class ToldEvent extends CoreEvent {
  const ToldEvent({required this.topic, required this.v, this.from = ''});

  /// The device it comes from. Empty: this computer's own engine.
  final String from;
  final String topic;
  final Map<String, Object?> v;

  @override
  Map<String, Object?> toJson() => {'t': 'told', 'from': from, 'topic': topic, 'v': v};
}

@immutable
sealed class InputEvent {
  const InputEvent();
  WireMessage toWire();
}

final class MoveInput extends InputEvent {
  const MoveInput(this.dx, this.dy);
  final double dx;
  final double dy;
  @override
  WireMessage toWire() => InMoveMessage(dx: dx, dy: dy);
}

/// Puts the pointer on a point of the picture this phone looks at, 0 to 1 both ways.
final class PointInput extends InputEvent {
  const PointInput(this.x, this.y, {required this.on});
  final double x;
  final double y;

  /// The stream, like `remote`.
  final String on;
  @override
  WireMessage toWire() => InPointMessage(x: x, y: y, on: on);
}

/// A pen above or on a point of the picture.
final class PenInput extends InputEvent {
  const PenInput(
    this.x,
    this.y, {
    required this.on,
    this.pressure = 0,
    this.tiltX = 0,
    this.tiltY = 0,
    this.eraser = false,
    this.down = false,
    this.near = true,
  });
  final double x;
  final double y;
  final String on;
  final double pressure;

  /// Degrees to the right.
  final double tiltX;

  /// Degrees towards the person.
  final double tiltY;
  final bool eraser;
  final bool down;
  final bool near;
  @override
  WireMessage toWire() => InPenMessage(
    x: x,
    y: y,
    on: on,
    p: pressure,
    tx: tiltX,
    ty: tiltY,
    e: eraser,
    d: down,
    n: near,
  );
}

final class ScrollInput extends InputEvent {
  const ScrollInput(this.dx, this.dy);
  final double dx;
  final double dy;
  @override
  WireMessage toWire() => InScrollMessage(dx: dx, dy: dy);
}

final class ZoomInput extends InputEvent {
  const ZoomInput(this.d);
  final double d;
  @override
  WireMessage toWire() => InZoomMessage(d: d);
}

final class ButtonInput extends InputEvent {
  const ButtonInput(this.button, {required this.down});
  final MouseButton button;
  final bool down;
  @override
  WireMessage toWire() => InButtonMessage(b: button, down: down);
}

final class KeyInput extends InputEvent {
  const KeyInput(this.code, {required this.down});
  final int code;
  final bool down;
  @override
  WireMessage toWire() => InKeyMessage(code: code, down: down);
}

final class ComboInput extends InputEvent {
  const ComboInput(this.codes);
  final List<int> codes;
  @override
  WireMessage toWire() => InComboMessage(codes: codes);
}

final class TextInput extends InputEvent {
  const TextInput(this.s, {this.back = 0});
  final String s;
  final int back;
  @override
  WireMessage toWire() => InTextMessage(s: s, back: back);
}

final class MediaInput extends InputEvent {
  const MediaInput(this.k);
  final MediaKey k;
  @override
  WireMessage toWire() => InMediaMessage(k: k);
}

/// Wire protocol messages exchanged over the Noise-encrypted link.
@immutable
sealed class WireMessage {
  const WireMessage();

  String get tag;
  Map<String, Object?> toJson();

  factory WireMessage.fromJson(Map<String, Object?> json) {
    final tag = json['t'] as String? ?? '';
    return switch (tag) {
      'hello' => HelloMessage(
        v: (json['v'] as num?)?.toInt() ?? 1,
        id: json['id'] as String? ?? '',
        name: json['name'] as String? ?? '',
        kind: DeviceKind.fromWire(json['kind'] as String?),
        app: json['app'] as String? ?? '',
        can: [
          for (final r in (json['can'] as List<Object?>? ?? const []))
            ?RoleId.tryFromWire(r as String?),
        ],
      ),
      'ping' => PingMessage(n: (json['n'] as num?)?.toInt() ?? 0),
      'pong' => PongMessage(n: (json['n'] as num?)?.toInt() ?? 0),
      'bye' => ByeMessage(why: ByeReason.fromWire(json['why'] as String?)),
      'role.start' => RoleStartMessage(
        role: RoleId.fromWire(json['role'] as String?),
        settings: _mapOf(json['settings']),
      ),
      'role.change' => RoleChangeMessage(
        role: RoleId.fromWire(json['role'] as String?),
        settings: _mapOf(json['settings']),
      ),
      'role.stop' => RoleStopMessage(role: RoleId.fromWire(json['role'] as String?)),
      'role.state' => RoleStateMessage(
        role: RoleId.fromWire(json['role'] as String?),
        run: RoleRun.fromWire(json['run'] as String?),
        settings: _mapOf(json['settings']),
        usedBy: json['used_by'] as String?,
        problem: json['problem'] is Map<String, Object?>
            ? AppFailure.fromJson(json['problem'] as Map<String, Object?>)
            : null,
      ),
      'rtc.offer' => RtcOfferMessage(
        s: json['s'] as String? ?? '',
        sdp: json['sdp'] as String? ?? '',
      ),
      'rtc.answer' => RtcAnswerMessage(
        s: json['s'] as String? ?? '',
        sdp: json['sdp'] as String? ?? '',
        of: json['of'] as String?,
      ),
      'rtc.ice' => RtcIceMessage(
        s: json['s'] as String? ?? '',
        c: json['c'] as String? ?? '',
        mid: json['mid'] as String?,
        line: (json['line'] as num?)?.toInt(),
      ),
      'rtc.close' => RtcCloseMessage(s: json['s'] as String? ?? '', of: json['of'] as String?),
      'in.move' => InMoveMessage(
        dx: (json['dx'] as num?)?.toDouble() ?? 0,
        dy: (json['dy'] as num?)?.toDouble() ?? 0,
      ),
      'in.point' => InPointMessage(
        x: (json['x'] as num?)?.toDouble() ?? 0,
        y: (json['y'] as num?)?.toDouble() ?? 0,
        on: json['on'] as String? ?? '',
      ),
      'in.pen' => InPenMessage(
        x: (json['x'] as num?)?.toDouble() ?? 0,
        y: (json['y'] as num?)?.toDouble() ?? 0,
        on: json['on'] as String? ?? '',
        p: (json['p'] as num?)?.toDouble() ?? 0,
        tx: (json['tx'] as num?)?.toDouble() ?? 0,
        ty: (json['ty'] as num?)?.toDouble() ?? 0,
        e: json['e'] == true,
        d: json['d'] == true,
        n: json['n'] == true,
      ),
      'in.scroll' => InScrollMessage(
        dx: (json['dx'] as num?)?.toDouble() ?? 0,
        dy: (json['dy'] as num?)?.toDouble() ?? 0,
      ),
      'in.zoom' => InZoomMessage(d: (json['d'] as num?)?.toDouble() ?? 0),
      'in.button' => InButtonMessage(
        b: MouseButton.fromWire(json['b'] as String?),
        down: json['down'] as bool? ?? false,
      ),
      'in.key' => InKeyMessage(
        code: (json['code'] as num?)?.toInt() ?? 0,
        down: json['down'] as bool? ?? false,
      ),
      'in.combo' => InComboMessage(
        codes: [for (final c in (json['codes'] as List<Object?>? ?? const [])) (c as num).toInt()],
      ),
      'in.text' => InTextMessage(
        s: json['s'] as String? ?? '',
        back: (json['back'] as num?)?.toInt() ?? 0,
      ),
      'in.media' => InMediaMessage(k: MediaKey.fromWire(json['k'] as String?)),
      'deck.state' => DeckStateMessage(deck: Deck.fromJson(_mapOf(json['deck']))),
      'deck.put' => DeckPutMessage(deck: Deck.fromJson(_mapOf(json['deck']))),
      'deck.run' => DeckRunMessage(
        id: json['id'] as String? ?? '',
        long: json['long'] as bool? ?? false,
      ),
      'presets.state' => PresetsStateMessage(
        presets: [
          for (final p in (json['presets'] as List<Object?>? ?? const []))
            if (p is Map<String, Object?>) Preset.fromJson(p),
        ],
      ),
      'presets.put' => PresetsPutMessage(
        presets: [
          for (final p in (json['presets'] as List<Object?>? ?? const []))
            if (p is Map<String, Object?>) Preset.fromJson(p),
        ],
      ),
      'preset.start' => PresetStartMessage(id: json['id'] as String? ?? ''),
      'preset.stop' => const PresetStopMessage(),
      'computer' => ComputerMessage(info: ComputerInfo.fromJson(_mapOf(json['info']))),
      'phone' => PhoneMessage(
        battery: (json['battery'] as num?)?.toInt(),
        charging: json['charging'] as bool? ?? false,
        hot: json['hot'] as bool? ?? false,
        cable: json['cable'] as bool? ?? false,
      ),
      'levels' => LevelsMessage(
        role: RoleId.fromWire(json['role'] as String?),
        v: [for (final x in (json['v'] as List<Object?>? ?? const [])) (x as num).toDouble()],
      ),
      'ring' => const RingMessage(),
      'toast' => ToastMessage(code: json['code'] as String? ?? ''),
      _ => UnknownMessage(rawTag: tag, payload: Map<String, Object?>.unmodifiable(json)),
    };
  }
}

final class HelloMessage extends WireMessage {
  const HelloMessage({
    required this.v,
    required this.id,
    required this.name,
    required this.kind,
    required this.app,
    required this.can,
  });
  final int v;
  final String id;
  final String name;
  final DeviceKind kind;
  final String app;
  final List<RoleId> can;
  @override
  String get tag => 'hello';
  @override
  Map<String, Object?> toJson() => {
    't': tag,
    'v': v,
    'id': id,
    'name': name,
    'kind': kind.wire,
    'app': app,
    'can': [for (final r in can) r.wire],
  };
  @override
  bool operator ==(Object other) =>
      other is HelloMessage &&
      other.v == v &&
      other.id == id &&
      other.name == name &&
      other.kind == kind &&
      other.app == app &&
      listEquals(other.can, can);
  @override
  int get hashCode => Object.hash(v, id, name, kind, app, Object.hashAll(can));
}

final class PingMessage extends WireMessage {
  const PingMessage({required this.n});
  final int n;
  @override
  String get tag => 'ping';
  @override
  Map<String, Object?> toJson() => {'t': tag, 'n': n};
  @override
  bool operator ==(Object other) => other is PingMessage && other.n == n;
  @override
  int get hashCode => n.hashCode;
}

final class PongMessage extends WireMessage {
  const PongMessage({required this.n});
  final int n;
  @override
  String get tag => 'pong';
  @override
  Map<String, Object?> toJson() => {'t': tag, 'n': n};
  @override
  bool operator ==(Object other) => other is PongMessage && other.n == n;
  @override
  int get hashCode => n.hashCode;
}

final class ByeMessage extends WireMessage {
  const ByeMessage({required this.why});
  final ByeReason why;
  @override
  String get tag => 'bye';
  @override
  Map<String, Object?> toJson() => {'t': tag, 'why': why.wire};
  @override
  bool operator ==(Object other) => other is ByeMessage && other.why == why;
  @override
  int get hashCode => why.hashCode;
}

final class RoleStartMessage extends WireMessage {
  const RoleStartMessage({required this.role, this.settings = const {}});
  final RoleId role;
  final Map<String, Object?> settings;
  @override
  String get tag => 'role.start';
  @override
  Map<String, Object?> toJson() => {'t': tag, 'role': role.wire, 'settings': settings};
  @override
  bool operator ==(Object other) =>
      other is RoleStartMessage && other.role == role && _deepEquals(other.settings, settings);
  @override
  int get hashCode => Object.hash(role, _deepHash(settings));
}

final class RoleChangeMessage extends WireMessage {
  const RoleChangeMessage({required this.role, this.settings = const {}});
  final RoleId role;
  final Map<String, Object?> settings;
  @override
  String get tag => 'role.change';
  @override
  Map<String, Object?> toJson() => {'t': tag, 'role': role.wire, 'settings': settings};
  @override
  bool operator ==(Object other) =>
      other is RoleChangeMessage && other.role == role && _deepEquals(other.settings, settings);
  @override
  int get hashCode => Object.hash(role, _deepHash(settings));
}

final class RoleStopMessage extends WireMessage {
  const RoleStopMessage({required this.role});
  final RoleId role;
  @override
  String get tag => 'role.stop';
  @override
  Map<String, Object?> toJson() => {'t': tag, 'role': role.wire};
  @override
  bool operator ==(Object other) => other is RoleStopMessage && other.role == role;
  @override
  int get hashCode => role.hashCode;
}

final class RoleStateMessage extends WireMessage {
  const RoleStateMessage({
    required this.role,
    required this.run,
    this.settings = const {},
    this.usedBy,
    this.problem,
  });
  final RoleId role;
  final RoleRun run;
  final Map<String, Object?> settings;
  final String? usedBy;
  final AppFailure? problem;
  @override
  String get tag => 'role.state';
  @override
  Map<String, Object?> toJson() => {
    't': tag,
    'role': role.wire,
    'run': run.wire,
    'settings': settings,
    if (usedBy != null) 'used_by': usedBy,
    if (problem != null) 'problem': problem!.toJson(),
  };
  @override
  bool operator ==(Object other) =>
      other is RoleStateMessage &&
      other.role == role &&
      other.run == run &&
      _deepEquals(other.settings, settings) &&
      other.usedBy == usedBy &&
      other.problem == problem;
  @override
  int get hashCode => Object.hash(role, run, _deepHash(settings), usedBy, problem);
}

final class RtcOfferMessage extends WireMessage {
  const RtcOfferMessage({required this.s, required this.sdp});
  final String s;
  final String sdp;
  @override
  String get tag => 'rtc.offer';
  @override
  Map<String, Object?> toJson() => {'t': tag, 's': s, 'sdp': sdp};
  @override
  bool operator ==(Object other) => other is RtcOfferMessage && other.s == s && other.sdp == sdp;
  @override
  int get hashCode => Object.hash(s, sdp);
}

final class RtcAnswerMessage extends WireMessage {
  const RtcAnswerMessage({required this.s, required this.sdp, this.of});
  final String s;
  final String sdp;

  /// The `ice-ufrag` of the offer that it answers.
  final String? of;
  @override
  String get tag => 'rtc.answer';
  @override
  Map<String, Object?> toJson() => {'t': tag, 's': s, 'sdp': sdp, if (of != null) 'of': of};
  @override
  bool operator ==(Object other) =>
      other is RtcAnswerMessage && other.s == s && other.sdp == sdp && other.of == of;
  @override
  int get hashCode => Object.hash(s, sdp, of);
}

final class RtcIceMessage extends WireMessage {
  const RtcIceMessage({required this.s, required this.c, this.mid, this.line});
  final String s;
  final String c;
  final String? mid;
  final int? line;
  @override
  String get tag => 'rtc.ice';
  @override
  Map<String, Object?> toJson() => {
    't': tag,
    's': s,
    'c': c,
    if (mid != null) 'mid': mid,
    if (line != null) 'line': line,
  };
  @override
  bool operator ==(Object other) =>
      other is RtcIceMessage &&
      other.s == s &&
      other.c == c &&
      other.mid == mid &&
      other.line == line;
  @override
  int get hashCode => Object.hash(s, c, mid, line);
}

final class RtcCloseMessage extends WireMessage {
  const RtcCloseMessage({required this.s, this.of});
  final String s;

  /// The `ice-ufrag` of the offer that the connection began with.
  final String? of;
  @override
  String get tag => 'rtc.close';
  @override
  Map<String, Object?> toJson() => {'t': tag, 's': s, if (of != null) 'of': of};
  @override
  bool operator ==(Object other) => other is RtcCloseMessage && other.s == s && other.of == of;
  @override
  int get hashCode => Object.hash(s, of);
}

final class InMoveMessage extends WireMessage {
  const InMoveMessage({required this.dx, required this.dy});
  final double dx;
  final double dy;
  @override
  String get tag => 'in.move';
  @override
  Map<String, Object?> toJson() => {'t': tag, 'dx': dx, 'dy': dy};
  @override
  bool operator ==(Object other) => other is InMoveMessage && other.dx == dx && other.dy == dy;
  @override
  int get hashCode => Object.hash(dx, dy);
}

final class InPointMessage extends WireMessage {
  const InPointMessage({required this.x, required this.y, required this.on});
  final double x;
  final double y;
  final String on;
  @override
  String get tag => 'in.point';
  @override
  Map<String, Object?> toJson() => {'t': tag, 'x': x, 'y': y, 'on': on};
  @override
  bool operator ==(Object other) =>
      other is InPointMessage && other.x == x && other.y == y && other.on == on;
  @override
  int get hashCode => Object.hash(x, y, on);
}

final class InPenMessage extends WireMessage {
  const InPenMessage({
    required this.x,
    required this.y,
    required this.on,
    this.p = 0,
    this.tx = 0,
    this.ty = 0,
    this.e = false,
    this.d = false,
    this.n = false,
  });
  final double x;
  final double y;
  final String on;
  final double p;
  final double tx;
  final double ty;
  final bool e;
  final bool d;
  final bool n;
  @override
  String get tag => 'in.pen';
  @override
  Map<String, Object?> toJson() => {
    't': tag,
    'x': x,
    'y': y,
    'on': on,
    'p': p,
    'tx': tx,
    'ty': ty,
    'e': e,
    'd': d,
    'n': n,
  };
  @override
  bool operator ==(Object other) =>
      other is InPenMessage &&
      (other.x, other.y, other.on, other.p, other.tx, other.ty, other.e, other.d, other.n) ==
          (x, y, on, p, tx, ty, e, d, n);
  @override
  int get hashCode => Object.hash(x, y, on, p, tx, ty, e, d, n);
}

final class InScrollMessage extends WireMessage {
  const InScrollMessage({required this.dx, required this.dy});
  final double dx;
  final double dy;
  @override
  String get tag => 'in.scroll';
  @override
  Map<String, Object?> toJson() => {'t': tag, 'dx': dx, 'dy': dy};
  @override
  bool operator ==(Object other) => other is InScrollMessage && other.dx == dx && other.dy == dy;
  @override
  int get hashCode => Object.hash(dx, dy);
}

final class InZoomMessage extends WireMessage {
  const InZoomMessage({required this.d});
  final double d;
  @override
  String get tag => 'in.zoom';
  @override
  Map<String, Object?> toJson() => {'t': tag, 'd': d};
  @override
  bool operator ==(Object other) => other is InZoomMessage && other.d == d;
  @override
  int get hashCode => d.hashCode;
}

final class InButtonMessage extends WireMessage {
  const InButtonMessage({required this.b, required this.down});
  final MouseButton b;
  final bool down;
  @override
  String get tag => 'in.button';
  @override
  Map<String, Object?> toJson() => {'t': tag, 'b': b.wire, 'down': down};
  @override
  bool operator ==(Object other) => other is InButtonMessage && other.b == b && other.down == down;
  @override
  int get hashCode => Object.hash(b, down);
}

final class InKeyMessage extends WireMessage {
  const InKeyMessage({required this.code, required this.down});
  final int code;
  final bool down;
  @override
  String get tag => 'in.key';
  @override
  Map<String, Object?> toJson() => {'t': tag, 'code': code, 'down': down};
  @override
  bool operator ==(Object other) =>
      other is InKeyMessage && other.code == code && other.down == down;
  @override
  int get hashCode => Object.hash(code, down);
}

final class InComboMessage extends WireMessage {
  const InComboMessage({required this.codes});
  final List<int> codes;
  @override
  String get tag => 'in.combo';
  @override
  Map<String, Object?> toJson() => {'t': tag, 'codes': codes};
  @override
  bool operator ==(Object other) => other is InComboMessage && listEquals(other.codes, codes);
  @override
  int get hashCode => Object.hashAll(codes);
}

final class InTextMessage extends WireMessage {
  const InTextMessage({required this.s, this.back = 0});
  final String s;
  final int back;
  @override
  String get tag => 'in.text';
  @override
  Map<String, Object?> toJson() => {'t': tag, 's': s, 'back': back};
  @override
  bool operator ==(Object other) => other is InTextMessage && other.s == s && other.back == back;
  @override
  int get hashCode => Object.hash(s, back);
}

final class InMediaMessage extends WireMessage {
  const InMediaMessage({required this.k});
  final MediaKey k;
  @override
  String get tag => 'in.media';
  @override
  Map<String, Object?> toJson() => {'t': tag, 'k': k.wire};
  @override
  bool operator ==(Object other) => other is InMediaMessage && other.k == k;
  @override
  int get hashCode => k.hashCode;
}

final class DeckStateMessage extends WireMessage {
  const DeckStateMessage({required this.deck});
  final Deck deck;
  @override
  String get tag => 'deck.state';
  @override
  Map<String, Object?> toJson() => {'t': tag, 'deck': deck.toJson()};
  @override
  bool operator ==(Object other) => other is DeckStateMessage && other.deck == deck;
  @override
  int get hashCode => deck.hashCode;
}

final class DeckPutMessage extends WireMessage {
  const DeckPutMessage({required this.deck});
  final Deck deck;
  @override
  String get tag => 'deck.put';
  @override
  Map<String, Object?> toJson() => {'t': tag, 'deck': deck.toJson()};
  @override
  bool operator ==(Object other) => other is DeckPutMessage && other.deck == deck;
  @override
  int get hashCode => deck.hashCode;
}

final class DeckRunMessage extends WireMessage {
  const DeckRunMessage({required this.id, this.long = false});
  final String id;
  final bool long;
  @override
  String get tag => 'deck.run';
  @override
  Map<String, Object?> toJson() => {'t': tag, 'id': id, 'long': long};
  @override
  bool operator ==(Object other) => other is DeckRunMessage && other.id == id && other.long == long;
  @override
  int get hashCode => Object.hash(id, long);
}

final class PresetsStateMessage extends WireMessage {
  const PresetsStateMessage({required this.presets});
  final List<Preset> presets;
  @override
  String get tag => 'presets.state';
  @override
  Map<String, Object?> toJson() => {
    't': tag,
    'presets': [for (final p in presets) p.toJson()],
  };
  @override
  bool operator ==(Object other) =>
      other is PresetsStateMessage && listEquals(other.presets, presets);
  @override
  int get hashCode => Object.hashAll(presets);
}

final class PresetsPutMessage extends WireMessage {
  const PresetsPutMessage({required this.presets});
  final List<Preset> presets;
  @override
  String get tag => 'presets.put';
  @override
  Map<String, Object?> toJson() => {
    't': tag,
    'presets': [for (final p in presets) p.toJson()],
  };
  @override
  bool operator ==(Object other) =>
      other is PresetsPutMessage && listEquals(other.presets, presets);
  @override
  int get hashCode => Object.hashAll(presets);
}

final class PresetStartMessage extends WireMessage {
  const PresetStartMessage({required this.id});
  final String id;
  @override
  String get tag => 'preset.start';
  @override
  Map<String, Object?> toJson() => {'t': tag, 'id': id};
  @override
  bool operator ==(Object other) => other is PresetStartMessage && other.id == id;
  @override
  int get hashCode => id.hashCode;
}

final class PresetStopMessage extends WireMessage {
  const PresetStopMessage();
  @override
  String get tag => 'preset.stop';
  @override
  Map<String, Object?> toJson() => {'t': tag};
  @override
  bool operator ==(Object other) => other is PresetStopMessage;
  @override
  int get hashCode => tag.hashCode;
}

final class ComputerMessage extends WireMessage {
  const ComputerMessage({required this.info});
  final ComputerInfo info;
  @override
  String get tag => 'computer';
  @override
  Map<String, Object?> toJson() => {'t': tag, 'info': info.toJson()};
  @override
  bool operator ==(Object other) => other is ComputerMessage && other.info == info;
  @override
  int get hashCode => info.hashCode;
}

final class PhoneMessage extends WireMessage {
  const PhoneMessage({this.battery, this.charging = false, this.hot = false, this.cable = false});
  final int? battery;
  final bool charging;
  final bool hot;
  final bool cable;
  @override
  String get tag => 'phone';
  @override
  Map<String, Object?> toJson() => {
    't': tag,
    if (battery != null) 'battery': battery,
    'charging': charging,
    'hot': hot,
    'cable': cable,
  };
  @override
  bool operator ==(Object other) =>
      other is PhoneMessage &&
      other.battery == battery &&
      other.charging == charging &&
      other.hot == hot &&
      other.cable == cable;
  @override
  int get hashCode => Object.hash(battery, charging, hot, cable);
}

final class LevelsMessage extends WireMessage {
  const LevelsMessage({required this.role, required this.v});
  final RoleId role;
  final List<double> v;
  @override
  String get tag => 'levels';
  @override
  Map<String, Object?> toJson() => {'t': tag, 'role': role.wire, 'v': v};
  @override
  bool operator ==(Object other) =>
      other is LevelsMessage && other.role == role && listEquals(other.v, v);
  @override
  int get hashCode => Object.hash(role, Object.hashAll(v));
}

final class RingMessage extends WireMessage {
  const RingMessage();
  @override
  String get tag => 'ring';
  @override
  Map<String, Object?> toJson() => {'t': tag};
  @override
  bool operator ==(Object other) => other is RingMessage;
  @override
  int get hashCode => tag.hashCode;
}

final class ToastMessage extends WireMessage {
  const ToastMessage({required this.code});
  final String code;
  @override
  String get tag => 'toast';
  @override
  Map<String, Object?> toJson() => {'t': tag, 'code': code};
  @override
  bool operator ==(Object other) => other is ToastMessage && other.code == code;
  @override
  int get hashCode => code.hashCode;
}

final class UnknownMessage extends WireMessage {
  const UnknownMessage({required this.rawTag, required this.payload});
  final String rawTag;
  final Map<String, Object?> payload;
  @override
  String get tag => rawTag;
  @override
  Map<String, Object?> toJson() => Map<String, Object?>.of(payload);
  @override
  bool operator ==(Object other) =>
      other is UnknownMessage && other.rawTag == rawTag && _deepEquals(other.payload, payload);
  @override
  int get hashCode => Object.hash(rawTag, _deepHash(payload));
}

Map<String, Object?> _mapOf(Object? v) {
  if (v is Map<String, Object?>) return v;
  if (v is Map) return {for (final e in v.entries) e.key.toString(): e.value};
  return const {};
}

bool _deepEquals(Object? a, Object? b) {
  if (identical(a, b)) return true;
  if (a is Map && b is Map) {
    if (a.length != b.length) return false;
    for (final k in a.keys) {
      if (!b.containsKey(k) || !_deepEquals(a[k], b[k])) return false;
    }
    return true;
  }
  if (a is List && b is List) {
    if (a.length != b.length) return false;
    for (var i = 0; i < a.length; i++) {
      if (!_deepEquals(a[i], b[i])) return false;
    }
    return true;
  }
  if (a is num && b is num) return a.toDouble() == b.toDouble();
  return a == b;
}

int _deepHash(Object? v) {
  if (v is Map) {
    return Object.hashAllUnordered([
      for (final e in v.entries) Object.hash(e.key, _deepHash(e.value)),
    ]);
  }
  if (v is List) return Object.hashAll([for (final x in v) _deepHash(x)]);
  return v.hashCode;
}

/// The ways a phone's camera can be the webcam of the computer.
extension Webcams on CoreState {
  static const _ways = [RoleId.camera, RoleId.scan, RoleId.avatar];

  /// Which of them the phone [id] does now, if any. An avatar can also be only data.
  (RoleId, RoleStatus)? webcam(String? id) {
    for (final r in _ways) {
      final s = roles[id]?[r];
      if (s == null || (r == RoleId.avatar && s.settings['send_as'] == 'vtuber')) continue;
      if (const {RoleRun.on, RoleRun.starting, RoleRun.paused}.contains(s.run)) return (r, s);
    }
    return null;
  }
}
