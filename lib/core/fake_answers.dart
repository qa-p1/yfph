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

/// The notifications of the story's phone.
const fakeNotes = <Map<String, Object?>>[
  {
    'key': 'mia',
    'app': 'Messages',
    'id': 'app.messages',
    'title': 'Mia',
    'text': 'Are we still on for 6?',
    'time': 3,
    'reply': true,
  },
  {
    'key': 'parcel',
    'app': 'Parcel',
    'id': 'app.parcel',
    'title': 'Parcel',
    'text': 'Out for delivery today',
    'time': 2,
  },
  {
    'key': 'dentist',
    'app': 'Calendar',
    'id': 'app.calendar',
    'title': 'Dentist',
    'text': 'Tomorrow, 9:30',
    'time': 1,
  },
  {
    'key': 'dad',
    'app': 'Phone',
    'id': 'app.phone',
    'title': 'Dad',
    'text': 'Incoming call',
    'time': 4,
    'call': 'ringing',
  },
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
  'pads': (_) => const {
    'pads': _musicPads,
    'filter': 0.44,
    'reverb': 0.22,
    'tempo': 120,
    'snap': true,
    'root': 0,
    'scale': 'minor',
    'scale_name': 'C minor',
    'steps': [0, 2, 3, 5, 7, 8, 10],
    'sound': true,
    'port': 'own',
    'own': true,
    'midi': true,
    'beat': false,
    'cross': 0.35,
    'decks': [
      {
        'title': 'Evening mix',
        'loading': false,
        'plays': true,
        'secs': 214,
        'at': 0.31,
        'speed': 1.0,
        'bpm': 122.0,
        'round': 4,
        'volume': 0.9,
      },
      {'title': null, 'loading': false, 'plays': false, 'at': 0, 'speed': 1, 'volume': 1},
    ],
  },
  'pads.rec': (v) => v['on'] == true ? const {} : const {'name': 'Pads 2026-01-01 20.00.mid'},
  'pads.ports': (_) => const {
    'own': true,
    'ports': ['Studio synth'],
  },
  'pads.songs': (_) => const {
    'any': true,
    'songs': [
      {'id': '1', 'name': 'Morning walk', 'folder': 'Album'},
      {'id': '2', 'name': 'Night drive', 'folder': 'Album'},
    ],
  },
  'pads.load': (_) => const {},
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
  'hotkeys': (_) => const {
    'keys': [
      {
        'id': 'mute',
        'name': 'Mute yfph Mic',
        'keys': [224, 226, 16],
      },
      {
        'id': 'camera',
        'name': 'Camera on or off',
        'keys': [224, 226, 25],
      },
      {
        'id': 'next_camera',
        'name': 'Next camera',
        'keys': [224, 226, 6],
      },
      {
        'id': 'ring',
        'name': 'Ring my phone',
        'keys': [224, 226, 21],
      },
      {
        'id': 'stop_all',
        'name': 'Stop all',
        'keys': [224, 226, 27],
      },
    ],
  },
  'hotkeys.set': (_) => const {},
  'edge': (_) => const {
    'order': ['me', 'phone-main'],
    'can': {'phone-main': true},
    'near': [
      {
        'id': 'mac',
        'name': 'MacBook',
        'kind': 'macos',
        'addresses': ['192.168.1.30'],
        'port': 47110,
        'session': 'abc',
      },
    ],
    'allow': true,
  },
  'touchpad.feel': (_) => const {'speed': 1.375, 'scroll': 1, 'natural': true},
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
  'phone.look': (_) => const {'touch': true, 'notes': true, 'android': true},
  'phone.settings': (_) => const {'done': true},
  'phone.shot': (_) => const {'path': '/home/me/Pictures/yfph/Phone.png'},
  'phone.record': (_) => const {'path': '/home/me/Videos/yfph/Phone.mp4', 'files': 1},
  'note.reply': (_) => const {'done': true},
  'note.dismiss': (_) => const {'done': true},
  'note.call': (_) => const {'done': true},
  'slides': (_) => const {
    'slide': {
      'number': 7,
      'count': 24,
      'title': 'One phone, ten tools',
      'next': 'How pairing works',
      'notes': 'Hold up the old phone. Ask who has one in a drawer. Pause for hands.',
    },
    'screens': [
      {'id': '1', 'name': 'Desk PC'},
    ],
    'screen': '1',
    'points': true,
  },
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
  'clip.text': (_) => const {},
  'watch': (_) {
    final now = DateTime.now();
    int ago(int hours, int minutes) =>
        now.subtract(Duration(hours: hours, minutes: minutes)).millisecondsSinceEpoch;
    return {
      'cams': [
        {
          'id': 'living',
          'name': 'Living room',
          'battery': 82,
          'charging': true,
          'night': true,
          'lost': false,
          'set': {
            'mode': 'pet',
            'area': [0.17, 0.52, 0.5, 0.45, 0.84, 0.5, 0.86, 0.74, 0.5, 0.78, 0.15, 0.74],
          },
        },
      ],
      'clips': [
        {
          'id': 'c1',
          'name': 'Living room',
          'what': 'Moved around',
          'kind': 'movement',
          'at': ago(0, 22),
          'secs': 14,
        },
        {
          'id': 'c2',
          'name': 'Living room',
          'what': 'Barked twice',
          'kind': 'sound',
          'at': ago(2, 34),
          'secs': 6,
        },
      ],
    };
  },
  'watch.set': (_) => const {},
  'watch.say': (_) => const {},
  'watch.remove': (_) => const {},
  'auto': (_) => {
    'rules': [
      {
        'id': 'zoom',
        'on': true,
        'undo': true,
        'when': {'kind': 'app', 'name': 'Zoom', 'open': true},
        'only': [
          {'kind': 'time', 'from': '09:00', 'to': '18:00'},
        ],
        'then': [
          {
            'kind': 'yfph',
            'args': {'do': 'start', 'id': 'camera'},
          },
          {
            'kind': 'yfph',
            'args': {'do': 'start', 'id': 'mic'},
          },
          {
            'kind': 'yfph',
            'args': {'do': 'quiet'},
          },
        ],
      },
      {
        'id': 'game',
        'on': true,
        'when': {'kind': 'game'},
        'then': [
          {
            'kind': 'yfph',
            'args': {'do': 'start', 'id': 'gamepad'},
          },
          {
            'kind': 'mixer',
            'args': {'name': 'Slack', 'muted': true},
          },
        ],
      },
      {
        'id': 'walk',
        'on': true,
        'when': {'kind': 'walk'},
        'then': [
          {'kind': 'lock', 'args': <String, Object?>{}},
          {
            'kind': 'media',
            'args': {'k': 'pause'},
          },
        ],
      },
      {
        'id': 'tag',
        'on': false,
        'when': {'kind': 'tag', 'id': '0a1b', 'name': 'the desk tag'},
        'then': [
          {
            'kind': 'yfph',
            'args': {'do': 'preset', 'id': 'streaming', 'name': 'Streaming'},
          },
        ],
      },
    ],
    'log': [
      {'at': 1798000000000, 'id': 'zoom', 'name': 'When Zoom opens', 'ok': true, 'why': ''},
      {
        'at': 1797990000000,
        'id': 'game',
        'name': 'When a game starts',
        'ok': false,
        'why': 'Slack makes no sound right now.',
      },
    ],
    'plugins': [
      {
        'id': 'smart-lights',
        'name': 'Smart lights',
        'icon': 'lightbulb',
        'about': 'Buttons for lights in your own network',
        'added': true,
        'on': true,
        'runs': true,
        'permissions': ['Talk to devices in your own network'],
        'asks': <String>[],
        'settings': [
          {'id': 'host', 'name': 'Address of the light', 'hint': '192.168.1.40', 'value': ''},
        ],
        'steps': [
          {'id': 'on', 'name': 'Light on', 'icon': 'lightbulb'},
          {'id': 'off', 'name': 'Light off', 'icon': 'lightbulbFilament'},
        ],
        'triggers': <Object?>[],
      },
      {
        'id': 'space-voices',
        'name': 'Space voices',
        'icon': 'planet',
        'about': 'Six new voices',
        'added': false,
        'permissions': <String>[],
      },
      {
        'id': 'farming-layout',
        'name': 'Farming layout',
        'icon': 'tractor',
        'about': 'For tractor games',
        'added': false,
        'permissions': <String>[],
      },
    ],
  },
  for (final t in const [
    'auto.put',
    'auto.remove',
    'auto.run',
    'plugins.get',
    'plugins.allow',
    'plugins.turn',
    'plugins.set',
    'plugins.remove',
    'plugins.again',
    'plugins.add',
    'plugins.make',
  ])
    t: (_) => const {},
  'auto.tag': (_) => const {'known': true},
  'deck': (_) => const {
    'on': ['scene_cam'],
    'corner': {'live': '2:14', 'mic': 'On', 'volume': '64%'},
  },
  'deck.do': (_) => const {'done': true},
  'deck.act': (_) => const {},
  'deck.obs': (_) => const {
    'scenes': ['Camera', 'Game', 'Break'],
    'inputs': ['Mic', 'Desktop audio'],
  },
  'shoot.frame': (_) => const {},
  'shoot.film': (v) => {
    'path': '/film.mp4',
    'name': 'Film.mp4',
    'secs': (v['order'] as List<Object?>? ?? const <Object?>[]).length / ((v['fps'] as num?) ?? 12),
  },
  'shoot.photo': (_) => const {'path': '/photo.jpg', 'name': 'Photo.jpg'},
  'shoot.open': (_) => const {},
  'shoot.hand': (_) => const {'up': false},
  'shoot.now': (_) => const {},
  'scan.save': (_) => const {'path': '/scan.pdf', 'name': 'Scan.pdf', 'folder': 'yfph'},
  'scan.open': (_) => const {},
  'scan.link': (_) => const {},
};

const _musicPads = [
  {'name': 'Kick', 'tone': 'cobalt'},
  {'name': 'Snare', 'tone': 'sun'},
  {'name': 'Hat', 'tone': 'plum'},
  {'name': 'Clap', 'tone': 'accent'},
  {'name': 'Tom', 'tone': 'apricot'},
  {'name': 'Rim', 'tone': 'cobalt'},
  {'name': 'Shaker', 'tone': 'sun'},
  {'name': 'Crash', 'tone': 'plum'},
  {'name': 'Bass C', 'tone': 'pine'},
  {'name': 'Bass Eb', 'tone': 'apricot'},
  {'name': 'Bass G', 'tone': 'cobalt'},
  {'name': 'Drop', 'tone': 'sun'},
  {'name': 'Vox 1', 'tone': 'mist'},
  {'name': 'Vox 2', 'tone': 'pine'},
  {'name': 'Riser', 'tone': 'apricot'},
  {'name': 'Loop', 'tone': 'cobalt'},
];
