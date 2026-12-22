import 'package:flutter/widgets.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/models.dart';

/// Metadata for every role in yfph: display name, subtitle, icon, route, group, and search words.
@immutable
class RoleMeta {
  const RoleMeta({
    required this.id,
    required this.title,
    required this.homeSubtitle,
    required this.listSubtitle,
    required this.icon,
    required this.route,
    required this.group,
    required this.keywords,
    this.badge,
  });

  final RoleId id;
  final String title;
  final String homeSubtitle;
  final String listSubtitle;
  final IconData icon;
  final String route;
  final String group;
  final List<String> keywords;
  final String? badge;

  bool matches(String query) {
    final q = query.trim().toLowerCase();
    if (q.isEmpty) return true;
    return title.toLowerCase().contains(q) ||
        homeSubtitle.toLowerCase().contains(q) ||
        listSubtitle.toLowerCase().contains(q) ||
        group.toLowerCase().contains(q) ||
        keywords.any((k) => k.toLowerCase().contains(q));
  }
}

/// Extra standalone screen entries listed in Roles ("Everything it can be").
@immutable
class RoleCatalogEntry {
  const RoleCatalogEntry({
    required this.title,
    required this.subtitle,
    required this.icon,
    required this.route,
    required this.group,
    required this.keywords,
    this.roleId,
    this.badge,
  });

  final String title;
  final String subtitle;
  final IconData icon;
  final String route;
  final String group;
  final List<String> keywords;
  final RoleId? roleId;
  final String? badge;

  bool matches(String query) {
    final q = query.trim().toLowerCase();
    if (q.isEmpty) return true;
    return title.toLowerCase().contains(q) ||
        subtitle.toLowerCase().contains(q) ||
        group.toLowerCase().contains(q) ||
        keywords.any((k) => k.toLowerCase().contains(q));
  }
}

/// Home screen role grid order matching `prototype/screens/Home.png`.
const homeGridRoles = <RoleId>[
  RoleId.camera,
  RoleId.mic,
  RoleId.touchpad,
  RoleId.keyboard,
  RoleId.gamepad,
  RoleId.screen,
  RoleId.deck,
  RoleId.pcSound,
];

const Map<RoleId, RoleMeta> roleMetas = {
  RoleId.camera: RoleMeta(
    id: RoleId.camera,
    title: 'Webcam',
    homeSubtitle: '1080p camera',
    listSubtitle: 'Background, filters, framing',
    icon: Ph.videoCamera,
    route: '/camera',
    group: 'Camera',
    keywords: ['camera', 'webcam', 'video', 'lens', 'blur', 'zoom', 'call'],
  ),
  RoleId.mic: RoleMeta(
    id: RoleId.mic,
    title: 'Mic',
    homeSubtitle: 'Noise removed',
    listSubtitle: 'Push-to-talk, noise removal',
    icon: Ph.microphone,
    route: '/mic',
    group: 'Voice and sound',
    keywords: ['mic', 'microphone', 'voice', 'audio', 'talk', 'mute'],
  ),
  RoleId.touchpad: RoleMeta(
    id: RoleId.touchpad,
    title: 'Touchpad',
    homeSubtitle: 'and air mouse',
    listSubtitle: 'Gestures, air mouse, laser',
    icon: Ph.cursorClick,
    route: '/touchpad',
    group: 'Mouse, keyboard, pen',
    keywords: ['touchpad', 'trackpad', 'mouse', 'pointer', 'cursor', 'laser', 'air'],
  ),
  RoleId.keyboard: RoleMeta(
    id: RoleId.keyboard,
    title: 'Keyboard',
    homeSubtitle: 'with numpad',
    listSubtitle: 'Numpad, shortcuts',
    icon: Ph.keyboard,
    route: '/keyboard',
    group: 'Mouse, keyboard, pen',
    keywords: ['keyboard', 'type', 'typing', 'keys', 'numpad', 'shortcuts'],
  ),
  RoleId.media: RoleMeta(
    id: RoleId.media,
    title: 'Media keys',
    homeSubtitle: 'play, volume',
    listSubtitle: 'Playback and volume control',
    icon: Ph.playPause,
    route: '/keyboard',
    group: 'Control',
    keywords: ['media', 'play', 'pause', 'volume', 'music'],
  ),
  RoleId.deck: RoleMeta(
    id: RoleId.deck,
    title: 'Deck',
    homeSubtitle: '16 buttons',
    listSubtitle: 'Buttons for anything',
    icon: Ph.squaresFour,
    route: '/deck',
    group: 'Control',
    keywords: ['deck', 'stream', 'macro', 'buttons', 'obs', 'shortcuts'],
  ),
  RoleId.slides: RoleMeta(
    id: RoleId.slides,
    title: 'Slides',
    homeSubtitle: 'Notes, timer',
    listSubtitle: 'Notes, timer, spotlight',
    icon: Ph.presentationChart,
    route: '/slides',
    group: 'Control',
    keywords: ['slides', 'present', 'presentation', 'powerpoint', 'keynote', 'clicker', 'timer'],
  ),
  RoleId.gamepad: RoleMeta(
    id: RoleId.gamepad,
    title: 'Gamepad',
    homeSubtitle: '6 layouts',
    listSubtitle: 'Tilt aim, vibration',
    icon: Ph.gameController,
    route: '/gamepad',
    group: 'Gaming and music',
    keywords: ['gamepad', 'controller', 'xbox', 'game', 'play', 'joystick'],
  ),
  RoleId.pcSound: RoleMeta(
    id: RoleId.pcSound,
    title: 'Sound',
    homeSubtitle: 'PC audio, mixer',
    listSubtitle: 'PC audio here, speakers, mixer',
    icon: Ph.speakerHifi,
    route: '/sound',
    group: 'Voice and sound',
    keywords: ['sound', 'audio', 'speaker', 'headphones', 'mixer', 'volume'],
  ),
  RoleId.phoneSound: RoleMeta(
    id: RoleId.phoneSound,
    title: 'Phone sound',
    homeSubtitle: 'Phone to PC',
    listSubtitle: 'Send phone audio to PC',
    icon: Ph.speakerHigh,
    route: '/sound',
    group: 'Voice and sound',
    keywords: ['phone sound', 'audio', 'playback'],
    badge: 'Android only',
  ),
  RoleId.party: RoleMeta(
    id: RoleId.party,
    title: 'Party mode',
    homeSubtitle: 'Up to 8 players',
    listSubtitle: 'Everyone is a player',
    icon: Ph.usersThree,
    route: '/party',
    group: 'Gaming and music',
    keywords: ['party', 'friends', 'buzzer', 'multiplayer', 'browser'],
  ),
  RoleId.screen: RoleMeta(
    id: RoleId.screen,
    title: 'Screen',
    homeSubtitle: 'second or mirror',
    listSubtitle: 'Extend or mirror',
    icon: Ph.monitor,
    route: '/screens',
    group: 'Screens',
    keywords: ['screen', 'monitor', 'display', 'second', 'extend', 'mirror'],
  ),
  RoleId.remote: RoleMeta(
    id: RoleId.remote,
    title: 'Control the PC',
    homeSubtitle: 'From the sofa',
    listSubtitle: 'From the sofa',
    icon: Ph.deviceMobile,
    route: '/remote',
    group: 'Screens',
    keywords: ['remote', 'desktop', 'sofa', 'couch', 'control'],
  ),
  RoleId.stream: RoleMeta(
    id: RoleId.stream,
    title: 'Game stream',
    homeSubtitle: 'Play PC games here',
    listSubtitle: 'Play PC games on phone',
    icon: Ph.monitorPlay,
    route: '/stream',
    group: 'Gaming and music',
    keywords: ['stream', 'game', 'play', 'remote'],
  ),
  RoleId.draw: RoleMeta(
    id: RoleId.draw,
    title: 'Drawing tablet',
    homeSubtitle: 'Pressure, tilt',
    listSubtitle: 'Pressure, tilt, signatures',
    icon: Ph.penNib,
    route: '/draw',
    group: 'Mouse, keyboard, pen',
    keywords: ['draw', 'drawing', 'tablet', 'pen', 'stylus', 'whiteboard', 'signature'],
  ),
  RoleId.wall: RoleMeta(
    id: RoleId.wall,
    title: 'Video wall and frame',
    homeSubtitle: 'Many devices',
    listSubtitle: 'Many devices, one picture',
    icon: Ph.gridFour,
    route: '/wall',
    group: 'Screens',
    keywords: ['wall', 'frame', 'clock', 'lamp', 'light', 'class'],
  ),
  RoleId.watch: RoleMeta(
    id: RoleId.watch,
    title: 'Watch',
    homeSubtitle: 'Pet, baby, home',
    listSubtitle: 'Security, baby and pet cam',
    icon: Ph.securityCamera,
    route: '/watch',
    group: 'Camera',
    keywords: ['watch', 'security', 'baby', 'pet', 'monitor', 'camera', 'alert'],
  ),
  RoleId.scan: RoleMeta(
    id: RoleId.scan,
    title: 'Document camera',
    homeSubtitle: 'Desk, pages, QR',
    listSubtitle: 'Straightens paper, scans codes',
    icon: Ph.fileText,
    route: '/scan',
    group: 'Camera',
    keywords: ['scan', 'document', 'pdf', 'ocr', 'text', 'barcode', 'qr', 'desk', 'camera'],
  ),
  RoleId.shoot: RoleMeta(
    id: RoleId.shoot,
    title: 'Shoot',
    homeSubtitle: 'Time-lapse, shutter',
    listSubtitle: 'Time-lapse, stop motion, remote shutter',
    icon: Ph.timer,
    route: '/shoot',
    group: 'Camera',
    keywords: ['shoot', 'timelapse', 'time-lapse', 'stop motion', 'shutter', 'photo', 'camera'],
  ),
  RoleId.avatar: RoleMeta(
    id: RoleId.avatar,
    title: 'Avatar',
    homeSubtitle: 'Face & body track',
    listSubtitle: 'Face and body tracking',
    icon: Ph.smiley,
    route: '/avatar',
    group: 'Camera',
    keywords: ['avatar', 'vtuber', 'vrm', 'face', 'tracking', 'camera'],
  ),
  RoleId.dictate: RoleMeta(
    id: RoleId.dictate,
    title: 'Dictate and translate',
    homeSubtitle: 'Voice to text',
    listSubtitle: 'Voice to text, live captions',
    icon: Ph.closedCaptioning,
    route: '/dictate',
    group: 'Voice and sound',
    keywords: ['dictate', 'speech', 'captions', 'translate', 'voice', 'text'],
  ),
  RoleId.pads: RoleMeta(
    id: RoleId.pads,
    title: 'Music pads',
    homeSubtitle: 'MIDI, piano, DJ',
    listSubtitle: 'MIDI, piano, DJ',
    icon: Ph.pianoKeys,
    route: '/pads',
    group: 'Gaming and music',
    keywords: ['pads', 'music', 'midi', 'piano', 'dj', 'drums', 'synth'],
  ),
  RoleId.access: RoleMeta(
    id: RoleId.access,
    title: 'Easy control',
    homeSubtitle: 'Head, voice, switch',
    listSubtitle: 'Face, voice, big buttons',
    icon: Ph.personArmsSpread,
    route: '/access',
    group: 'Control',
    keywords: ['access', 'accessibility', 'head', 'switch', 'voice', 'easy'],
  ),
};

/// Complete grouped catalog shown on Roles ("Everything it can be"), matching `prototype/screens/Roles.png`.
const List<RoleCatalogEntry> allRoleCatalog = [
  // Camera
  RoleCatalogEntry(
    roleId: RoleId.camera,
    title: 'Webcam',
    subtitle: 'Background, filters, framing',
    icon: Ph.videoCamera,
    route: '/camera',
    group: 'Camera',
    keywords: ['camera', 'webcam', 'video', 'blur', 'zoom'],
  ),
  RoleCatalogEntry(
    roleId: RoleId.camera,
    title: 'Multi-camera',
    subtitle: 'Several phones, one picture',
    icon: Ph.squaresFour,
    route: '/multicam',
    group: 'Camera',
    keywords: ['multicam', 'multi-camera', 'camera', 'webcam', 'video', 'pip', 'switch'],
  ),
  RoleCatalogEntry(
    roleId: RoleId.scan,
    title: 'Document camera',
    subtitle: 'Straightens paper, scans codes',
    icon: Ph.fileText,
    route: '/scan',
    group: 'Camera',
    keywords: ['document', 'scan', 'camera', 'pdf', 'ocr', 'qr', 'barcode'],
  ),
  RoleCatalogEntry(
    roleId: RoleId.avatar,
    title: 'Avatar',
    subtitle: 'Face and body tracking',
    icon: Ph.smiley,
    route: '/avatar',
    group: 'Camera',
    keywords: ['avatar', 'vtuber', 'vrm', 'tracking', 'camera', 'video'],
  ),
  RoleCatalogEntry(
    roleId: RoleId.watch,
    title: 'Watch',
    subtitle: 'Security, baby and pet cam',
    icon: Ph.securityCamera,
    route: '/watch',
    group: 'Camera',
    keywords: ['watch', 'baby', 'pet', 'security', 'camera', 'video'],
  ),
  RoleCatalogEntry(
    roleId: RoleId.shoot,
    title: 'Shoot',
    subtitle: 'Time-lapse, stop motion, remote shutter',
    icon: Ph.timer,
    route: '/shoot',
    group: 'Camera',
    keywords: ['shoot', 'time-lapse', 'stop motion', 'shutter', 'camera', 'photo'],
  ),
  // Voice and sound
  RoleCatalogEntry(
    roleId: RoleId.mic,
    title: 'Mic',
    subtitle: 'Push-to-talk, noise removal',
    icon: Ph.microphone,
    route: '/mic',
    group: 'Voice and sound',
    keywords: ['mic', 'microphone', 'voice', 'audio', 'talk'],
  ),
  RoleCatalogEntry(
    roleId: RoleId.mic,
    title: 'Voice changer',
    subtitle: 'Live, in any app',
    icon: Ph.maskHappy,
    route: '/voice',
    group: 'Voice and sound',
    keywords: ['voice', 'changer', 'pitch', 'robot', 'mic', 'audio'],
  ),
  RoleCatalogEntry(
    roleId: RoleId.mic,
    title: 'Soundboard',
    subtitle: 'Your clips on tap',
    icon: Ph.musicNotes,
    route: '/soundboard',
    group: 'Voice and sound',
    keywords: ['soundboard', 'clips', 'sfx', 'meme', 'audio'],
  ),
  RoleCatalogEntry(
    roleId: RoleId.dictate,
    title: 'Dictate and translate',
    subtitle: 'Voice to text, live captions',
    icon: Ph.closedCaptioning,
    route: '/dictate',
    group: 'Voice and sound',
    keywords: ['dictate', 'translate', 'captions', 'speech', 'voice'],
  ),
  RoleCatalogEntry(
    roleId: RoleId.pcSound,
    title: 'Sound',
    subtitle: 'PC audio here, speakers, mixer',
    icon: Ph.speakerHifi,
    route: '/sound',
    group: 'Voice and sound',
    keywords: ['sound', 'audio', 'mixer', 'speakers', 'headphones'],
  ),
  // Mouse, keyboard, pen
  RoleCatalogEntry(
    roleId: RoleId.touchpad,
    title: 'Touchpad',
    subtitle: 'Gestures, air mouse, laser',
    icon: Ph.cursorClick,
    route: '/touchpad',
    group: 'Mouse, keyboard, pen',
    keywords: ['touchpad', 'mouse', 'trackpad', 'air mouse', 'laser'],
  ),
  RoleCatalogEntry(
    roleId: RoleId.keyboard,
    title: 'Keyboard',
    subtitle: 'Numpad, shortcuts',
    icon: Ph.keyboard,
    route: '/keyboard',
    group: 'Mouse, keyboard, pen',
    keywords: ['keyboard', 'type', 'numpad', 'shortcuts'],
  ),
  RoleCatalogEntry(
    roleId: RoleId.draw,
    title: 'Drawing tablet',
    subtitle: 'Pressure, tilt, signatures',
    icon: Ph.penNib,
    route: '/draw',
    group: 'Mouse, keyboard, pen',
    keywords: ['drawing', 'tablet', 'pen', 'stylus', 'whiteboard', 'signature'],
  ),
  RoleCatalogEntry(
    roleId: RoleId.touchpad,
    title: 'Jog wheel',
    subtitle: 'For editing video',
    icon: Ph.vinylRecord,
    route: '/jog',
    group: 'Mouse, keyboard, pen',
    keywords: ['jog', 'wheel', 'video', 'edit', 'shuttle', 'resolve'],
  ),
  RoleCatalogEntry(
    title: 'No-install mode',
    subtitle: 'Works over Bluetooth',
    icon: Ph.bluetooth,
    route: '/bluetooth',
    group: 'Mouse, keyboard, pen',
    keywords: ['bluetooth', 'hid', 'no-install', 'keyboard', 'mouse', 'tv'],
    badge: 'Android only',
  ),
  // Gaming and music
  RoleCatalogEntry(
    roleId: RoleId.gamepad,
    title: 'Gamepad',
    subtitle: 'Tilt aim, vibration',
    icon: Ph.gameController,
    route: '/gamepad',
    group: 'Gaming and music',
    keywords: ['gamepad', 'controller', 'xbox', 'game'],
  ),
  RoleCatalogEntry(
    roleId: RoleId.gamepad,
    title: 'Wheel and more',
    subtitle: 'Flight, arcade, dance',
    icon: Ph.steeringWheel,
    route: '/layouts',
    group: 'Gaming and music',
    keywords: ['wheel', 'steering', 'flight', 'arcade', 'dance', 'layouts', 'game'],
  ),
  RoleCatalogEntry(
    roleId: RoleId.party,
    title: 'Party mode',
    subtitle: 'Everyone is a player',
    icon: Ph.usersThree,
    route: '/party',
    group: 'Gaming and music',
    keywords: ['party', 'friends', 'buzzer', 'multiplayer', 'game'],
  ),
  RoleCatalogEntry(
    roleId: RoleId.pads,
    title: 'Music pads',
    subtitle: 'MIDI, piano, DJ',
    icon: Ph.pianoKeys,
    route: '/pads',
    group: 'Gaming and music',
    keywords: ['music', 'pads', 'midi', 'piano', 'dj'],
  ),
  // Screens
  RoleCatalogEntry(
    roleId: RoleId.screen,
    title: 'Second screen',
    subtitle: 'Extend or mirror',
    icon: Ph.monitor,
    route: '/screens',
    group: 'Screens',
    keywords: ['second', 'screen', 'monitor', 'display', 'extend', 'mirror'],
  ),
  RoleCatalogEntry(
    roleId: RoleId.remote,
    title: 'Control the PC',
    subtitle: 'From the sofa',
    icon: Ph.deviceMobile,
    route: '/remote',
    group: 'Screens',
    keywords: ['remote', 'control', 'sofa', 'couch', 'screen'],
  ),
  RoleCatalogEntry(
    roleId: RoleId.wall,
    title: 'Video wall and frame',
    subtitle: 'Many devices, one picture',
    icon: Ph.gridFour,
    route: '/wall',
    group: 'Screens',
    keywords: ['wall', 'frame', 'clock', 'light', 'class', 'screen'],
  ),
  // Control
  RoleCatalogEntry(
    roleId: RoleId.deck,
    title: 'Deck',
    subtitle: 'Buttons for anything',
    icon: Ph.squaresFour,
    route: '/deck',
    group: 'Control',
    keywords: ['deck', 'macro', 'buttons', 'obs'],
  ),
  RoleCatalogEntry(
    title: 'PC monitor',
    subtitle: 'Stats, sleep, wake, lock',
    icon: Ph.gauge,
    route: '/stats',
    group: 'Control',
    keywords: ['stats', 'monitor', 'cpu', 'gpu', 'temp', 'power', 'sleep', 'lock', 'wake'],
  ),
  RoleCatalogEntry(
    title: 'TV remote',
    subtitle: 'TVs and streaming sticks',
    icon: Ph.television,
    route: '/tv',
    group: 'Control',
    keywords: ['tv', 'remote', 'roku', 'cast', 'projector'],
  ),
  RoleCatalogEntry(
    roleId: RoleId.slides,
    title: 'Slides',
    subtitle: 'Notes, timer, spotlight',
    icon: Ph.presentationChart,
    route: '/slides',
    group: 'Control',
    keywords: ['slides', 'present', 'powerpoint', 'keynote', 'timer'],
  ),
  RoleCatalogEntry(
    roleId: RoleId.access,
    title: 'Easy control',
    subtitle: 'Face, voice, big buttons',
    icon: Ph.personArmsSpread,
    route: '/access',
    group: 'Control',
    keywords: ['easy', 'access', 'accessibility', 'head', 'switch'],
  ),
  RoleCatalogEntry(
    title: 'Automations',
    subtitle: 'When this, do that',
    icon: Ph.lightning,
    route: '/auto',
    group: 'Control',
    keywords: ['automations', 'auto', 'rules', 'triggers', 'plugins'],
  ),
];

/// Resolves a swatch name from JSON (`cobalt`, `night`, `sun`, `brick`, `pine`, `plum`, `apricot`, `mist`).
YfSwatch swatchByName(String name) =>
    YfSwatch.values.where((s) => s.name == name).firstOrNull ?? YfSwatch.cobalt;

/// Resolves a Phosphor icon by camelCase name.
IconData iconByName(String name) => _namedIcons[name] ?? Ph.sparkle;

/// Common searchable icons for the Deck button icon picker (fast indexed map).
const Map<String, IconData> deckIconCatalog = _namedIcons;

const Map<String, IconData> _namedIcons = {
  'videoCamera': Ph.videoCamera,
  'microphone': Ph.microphone,
  'microphoneSlash': Ph.microphoneSlash,
  'gameController': Ph.gameController,
  'broadcast': Ph.broadcast,
  'presentationChart': Ph.presentationChart,
  'penNib': Ph.penNib,
  'couch': Ph.couch,
  'chalkboardTeacher': Ph.chalkboardTeacher,
  'baby': Ph.baby,
  'coffee': Ph.coffee,
  'camera': Ph.camera,
  'musicNotes': Ph.musicNotes,
  'chats': Ph.chats,
  'speakerHigh': Ph.speakerHigh,
  'speakerHifi': Ph.speakerHifi,
  'globe': Ph.globe,
  'columns': Ph.columns,
  'crop': Ph.crop,
  'clipboardText': Ph.clipboardText,
  'folder': Ph.folder,
  'lockSimple': Ph.lockSimple,
  'plus': Ph.plus,
  'rocketLaunch': Ph.rocketLaunch,
  'stop': Ph.stop,
  'play': Ph.play,
  'pause': Ph.pause,
  'lightning': Ph.lightning,
  'star': Ph.star,
  'sparkle': Ph.sparkle,
  'house': Ph.house,
  'monitor': Ph.monitor,
  'keyboard': Ph.keyboard,
  'cursorClick': Ph.cursorClick,
  'squaresFour': Ph.squaresFour,
  'deviceMobile': Ph.deviceMobile,
  'desktop': Ph.desktop,
  'laptop': Ph.laptop,
  'fileText': Ph.fileText,
  'envelope': Ph.envelope,
  'bell': Ph.bell,
  'bellRinging': Ph.bellRinging,
  'gearSix': Ph.gearSix,
  'television': Ph.television,
  'gauge': Ph.gauge,
  'timer': Ph.timer,
  'moon': Ph.moon,
  'sun': Ph.sun,
  'power': Ph.power,
  'bluetooth': Ph.bluetooth,
  'wifiHigh': Ph.wifiHigh,
  'usb': Ph.usb,
  'wrench': Ph.wrench,
  'sliders': Ph.sliders,
  'eye': Ph.eye,
  'hand': Ph.hand,
  'heart': Ph.heart,
  'fire': Ph.fire,
  'trophy': Ph.trophy,
  'ghost': Ph.ghost,
  'robot': Ph.robot,
  'radio': Ph.radio,
  'alien': Ph.alien,
  'balloon': Ph.balloon,
  'filmStrip': Ph.filmStrip,
  'phone': Ph.phone,
  'megaphone': Ph.megaphone,
  'cloudRain': Ph.cloudRain,
  'vinylRecord': Ph.vinylRecord,
  'pianoKeys': Ph.pianoKeys,
  'steeringWheel': Ph.steeringWheel,
  'airplane': Ph.airplane,
  'sword': Ph.sword,
  'mapTrifold': Ph.mapTrifold,
  'scissors': Ph.scissors,
  'arrowCounterClockwise': Ph.arrowCounterClockwise,
  'magnifyingGlassPlus': Ph.magnifyingGlassPlus,
  'export': Ph.export,
  'terminalWindow': Ph.terminalWindow,
  'plug': Ph.plug,
  'code': Ph.code,
  'magicWand': Ph.magicWand,
  'maskHappy': Ph.maskHappy,
  'smiley': Ph.smiley,
  'pawPrint': Ph.pawPrint,
  'securityCamera': Ph.securityCamera,
  'closedCaptioning': Ph.closedCaptioning,
  'personArmsSpread': Ph.personArmsSpread,
  'gridFour': Ph.gridFour,
  'usersThree': Ph.usersThree,
};
