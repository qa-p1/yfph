/// What a computer of the prototype's story answers, for screenshots, tests and `YFPH_FAKE=1`.
typedef Answer = Map<String, Object?>? Function(Map<String, Object?> v);

const _pads = [
  {
    'id': 'applause',
    'label': 'Applause',
    'icon': 'handsClapping',
    'page': 'Stream',
    'tone': 'cobalt',
  },
  {'id': 'drum_roll', 'label': 'Drum roll', 'icon': 'musicNotes', 'page': 'Stream', 'tone': 'sun'},
  {'id': 'air_horn', 'label': 'Air horn', 'icon': 'megaphone', 'page': 'Stream', 'tone': 'brick'},
  {'id': 'crickets', 'label': 'Crickets', 'icon': 'moonStars', 'page': 'Stream', 'tone': 'night'},
  {'id': 'wrong', 'label': 'Wrong!', 'icon': 'xCircle', 'page': 'Stream', 'tone': 'mist'},
  {'id': 'rimshot', 'label': 'Rimshot', 'icon': 'vinylRecord', 'page': 'Stream', 'tone': 'pine'},
  {'id': 'suspense', 'label': 'Suspense', 'icon': 'ghost', 'page': 'Stream', 'tone': 'plum'},
  {'id': 'intro_song', 'label': 'Intro song', 'icon': 'disc', 'page': 'Stream', 'tone': 'apricot'},
  {'id': 'bell', 'label': 'Bell', 'icon': 'bell', 'page': 'Stream', 'tone': 'night'},
  {'id': 'level_up', 'label': 'Level up', 'icon': 'trophy', 'page': 'Stream', 'tone': 'mist'},
  {'id': 'rain', 'label': 'Rain loop', 'icon': 'cloudRain', 'page': 'Stream', 'tone': 'pine'},
  {'id': 'laugh', 'label': 'Laugh', 'icon': 'smiley', 'page': 'Meme', 'tone': 'sun'},
  {'id': 'boing', 'label': 'Boing', 'icon': 'arrowsVertical', 'page': 'Meme', 'tone': 'pine'},
  {'id': 'lofi', 'label': 'Lo-fi loop', 'icon': 'headphones', 'page': 'Music', 'tone': 'plum'},
];

/// The answers by topic. Null says nothing.
Map<String, Answer> fakeAnswers() => {
  'sounds': (_) => const {
    'pads': _pads,
    'playing': [
      {'id': 'intro_song', 'at': 0.6},
    ],
  },
  'sounds.tap': (_) => const {},
  'sounds.stop': (_) => null,
  'sounds.put': (_) => const {},
  'sounds.drop': (_) => const {},
  'mixer': (_) => const {
    'volume': 0.64,
    'muted': false,
    'mic_muted': false,
    'outputs': [
      {'id': 'head', 'name': 'Speakers on Desk PC', 'on': true},
      {'id': 'tv', 'name': 'TV', 'on': false},
    ],
    'apps': [
      {'id': 'game', 'name': 'Game', 'volume': 0.80, 'muted': false},
      {'id': 'discord', 'name': 'Discord', 'volume': 0.55, 'muted': false},
      {'id': 'spotify', 'name': 'Spotify', 'volume': 0.30, 'muted': false},
      {'id': 'chrome', 'name': 'Chrome', 'volume': 0.45, 'muted': false},
    ],
  },
  'mixer.output': (_) => const {},
  'mixer.mic': (_) => const {},
  'playing': (_) => const {
    'title': 'Evening mix',
    'artist': 'Music app',
    'app': 'Music app',
    'playing': true,
  },
  'stats': (_) => const {
    'cpu': 31,
    'gpu': 58,
    'memory': 74,
    'temp': 62,
    'net_mb_s': 48,
    'disk_free_gb': 212,
    'disk_total_gb': 1000,
    'uptime_minutes': 372,
    'top': [
      {'name': 'Game', 'cpu_pct': 41, 'mem_mb': 6100},
      {'name': 'Discord', 'cpu_pct': 6, 'mem_mb': 600},
    ],
  },
  'director': (_) => const {},
  'setup': (_) => const {},
  'power': (_) => const {'macs': <Object?>[]},
  'power.do': (_) => const {},
  'file.part': (_) => const {},
  'look.photo': (_) => const {'background': 'my_photo.jpg'},
  'speakers.align': (_) => const {'phones': 2},
  'apps.list': (_) => const {
    'apps': [
      {'name': 'Discord', 'what': 'Discord'},
      {'name': 'Firefox', 'what': 'Firefox'},
      {'name': 'OBS Studio', 'what': 'OBS Studio'},
      {'name': 'yfmp', 'what': 'yfmp'},
    ],
  },
  'apps.open': (_) => const {},
  'screens.list': (_) => const {
    'asks': false,
    'displays': [
      {'id': '1', 'name': 'Desk PC', 'x': 0, 'y': 0, 'width': 1920, 'height': 1080, 'main': true},
    ],
    'windows': [
      {'id': 'w1', 'app': 'Discord', 'title': 'Team chat', 'width': 1200, 'height': 800},
      {'id': 'w2', 'app': 'Music player', 'title': 'Evening mix', 'width': 900, 'height': 700},
      {'id': 'w3', 'app': 'System monitor', 'title': 'Processes', 'width': 900, 'height': 700},
    ],
  },
  'wall': (_) => const {
    'ratio': 350 / 330,
    'lined_up': true,
    'scanning': false,
    'showing': false,
    'source': {'kind': 'display', 'id': '1'},
    'tiles': [
      {'id': 'ipad', 'name': 'iPad', 'x': 0.3257, 'y': 0.2424, 'w': 0.6514, 'h': 0.4571},
      {'id': 'phone', 'name': 'Phone', 'x': 0.84, 'y': 0.3485, 'w': 0.32, 'h': 0.6571},
      {'id': 'old', 'name': 'Old', 'x': 0.1571, 'y': 0.7576, 'w': 0.3143, 'h': 0.4571},
      {'id': 'tab', 'name': 'Tab', 'x': 0.4971, 'y': 0.7576, 'w': 0.3086, 'h': 0.4571},
      {'id': 'mini', 'name': 'Mini', 'x': 0.84, 'y': 0.8636, 'w': 0.32, 'h': 0.2571},
    ],
  },
  'wall.scan': (_) => const {'others': 5},
  'wall.photo': (_) => const {'found': 5, 'missing': <Object?>[]},
  'class': (_) => const {'on': false},
  'class.start': (_) => const {'on': true},
  'class.stop': (_) => const {'on': false},
  'page.open': (_) => const {'shown': true},
  'rest': (_) => const {'on': false},
  'photos.next': (_) => const {'jpg': ''},
  'agenda': (_) => const {
    'set': true,
    'title': 'Design review',
    'all_day': false,
    'at': 1798000200000,
  },
  'agenda.set': (_) => const {},
  'clip.picture': (_) => const {},
};
