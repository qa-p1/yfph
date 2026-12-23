import 'dart:async';
import 'dart:math' as math;
import 'dart:typed_data';

import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/fake_answers.dart';
import 'package:yfph/core/models.dart';

/// In-memory [CoreApi] holding the prototype's story for tests, screenshots, and `YFPH_FAKE=1`.
class FakeCore implements CoreApi {
  FakeCore({
    CoreState? start,
    this.delay = const Duration(milliseconds: 200),
    this.emitPeriodic = false,
  }) : _state = start ?? connected() {
    if (emitPeriodic) {
      _startTimers();
    }
  }

  final Duration delay;
  final bool emitPeriodic;
  CoreState _state;
  bool _disposed = false;

  final List<Command> recordedCommands = [];
  final List<InputEvent> recordedInputs = [];

  /// Lets the other side tell something by itself.
  void say(String topic, Map<String, Object?> v, [String from = 'pc']) =>
      emitEvent(ToldEvent(from: from, topic: topic, v: v));

  /// What the other side answers, by topic. Tests add their own.
  final Map<String, Answer> answers = fakeAnswers();

  final _stateController = StreamController<CoreState>.broadcast();
  final _eventController = StreamController<CoreEvent>.broadcast();
  final _levelControllers = <RoleId, StreamController<List<double>>>{};
  final _previewControllers = <String, StreamController<PreviewFrame>>{};
  Timer? _levelTimer;
  Timer? _previewTimer;
  int _tick = 0;

  static Set<RoleId> get _allPhoneRoles => RoleId.values.toSet();

  static Deck prototypeDeck() => const Deck(
    rev: 1,
    followApp: true,
    pages: [
      DeckPage(
        id: 'streaming',
        name: 'Streaming',
        app: 'obs',
        buttons: [
          DeckButton(
            id: 'live',
            label: 'Live',
            icon: 'broadcast',
            color: 'brick',
            alt: DeckFace(label: 'Live', icon: 'broadcast', color: 'brick'),
            tap: [
              DeckStep(kind: 'app', args: {'name': 'OBS', 'path': 'obs'}),
              DeckStep(kind: 'wait', args: {'ms': 3000}),
              DeckStep(kind: 'obs', args: {'do': 'stream', 'name': 'toggle'}),
            ],
          ),
          DeckButton(
            id: 'scene_cam',
            label: 'Scene: cam',
            icon: 'videoCamera',
            color: 'cobalt',
            tap: [
              DeckStep(kind: 'obs', args: {'do': 'scene', 'name': 'Camera'}),
            ],
          ),
          DeckButton(
            id: 'scene_game',
            label: 'Scene: game',
            icon: 'gameController',
            color: 'night',
            tap: [
              DeckStep(kind: 'obs', args: {'do': 'scene', 'name': 'Game'}),
            ],
          ),
          DeckButton(
            id: 'break',
            label: 'Break',
            icon: 'coffee',
            color: 'sun',
            tap: [
              DeckStep(kind: 'obs', args: {'do': 'scene', 'name': 'BRB'}),
            ],
          ),
          DeckButton(
            id: 'mic',
            label: 'Mic',
            icon: 'microphone',
            color: 'pine',
            tap: [
              DeckStep(kind: 'media', args: {'k': 'mute'}),
            ],
          ),
          DeckButton(
            id: 'cam',
            label: 'Cam',
            icon: 'camera',
            color: 'night',
            tap: [
              DeckStep(kind: 'obs', args: {'do': 'mute', 'name': 'Camera'}),
            ],
          ),
          DeckButton(
            id: 'sounds',
            label: 'Sounds',
            icon: 'musicNotes',
            color: 'night',
            tap: [
              DeckStep(kind: 'sound', args: {'path': 'applause', 'volume': 0.8}),
            ],
          ),
          DeckButton(
            id: 'chat',
            label: 'Chat',
            icon: 'chats',
            color: 'night',
            tap: [
              DeckStep(kind: 'text', args: {'s': "I'm live"}),
            ],
          ),
          DeckButton(
            id: 'volume',
            label: 'Volume',
            icon: 'speakerHigh',
            color: 'night',
            slider: true,
            tap: [
              DeckStep(kind: 'volume', args: {'to': 0.64}),
            ],
          ),
          DeckButton(
            id: 'browser',
            label: 'Browser',
            icon: 'globe',
            color: 'night',
            tap: [
              DeckStep(kind: 'website', args: {'url': 'https://example.com'}),
            ],
          ),
          DeckButton(
            id: 'two_windows',
            label: 'Two windows',
            icon: 'columns',
            color: 'night',
            tap: [
              DeckStep(kind: 'window', args: {'place': 'left'}),
            ],
          ),
          DeckButton(
            id: 'snip',
            label: 'Snip',
            icon: 'crop',
            color: 'night',
            tap: [
              DeckStep(
                kind: 'keys',
                args: {
                  'codes': [227, 225, 22],
                },
              ),
            ],
          ),
          DeckButton(
            id: 'paste_reply',
            label: 'Paste reply',
            icon: 'clipboardText',
            color: 'night',
            tap: [
              DeckStep(kind: 'text', args: {'s': 'Thanks for watching.'}),
            ],
          ),
          DeckButton(
            id: 'work_folder',
            label: 'Work folder',
            icon: 'folder',
            color: 'mist',
            folder: [
              DeckButton(
                id: 'wf_notes',
                label: 'Notes',
                icon: 'fileText',
                color: 'cobalt',
                tap: [
                  DeckStep(kind: 'app', args: {'name': 'Notes', 'path': 'notes'}),
                ],
              ),
              DeckButton(
                id: 'wf_mail',
                label: 'Mail',
                icon: 'envelope',
                color: 'pine',
                tap: [
                  DeckStep(kind: 'app', args: {'name': 'Mail', 'path': 'mail'}),
                ],
              ),
            ],
          ),
          DeckButton(
            id: 'lock',
            label: 'Lock',
            icon: 'lockSimple',
            color: 'night',
            tap: [DeckStep(kind: 'lock')],
          ),
        ],
      ),
      DeckPage(id: 'meeting', name: 'Meeting', app: 'zoom', buttons: []),
      DeckPage(id: 'editing', name: 'Editing', app: 'resolve', buttons: []),
      DeckPage(id: 'home', name: 'Home', buttons: []),
    ],
  );

  static List<Preset> prototypePresets() => const [
    Preset(
      id: 'meeting',
      name: 'Meeting',
      icon: 'videoCamera',
      color: 'cobalt',
      builtIn: true,
      roles: [
        PresetRole(role: RoleId.camera, settings: {'res': 1080, 'fps': 30, 'background': 'blur'}),
        PresetRole(role: RoleId.mic, settings: {'denoise': true, 'muted': false}),
      ],
    ),
    Preset(
      id: 'gaming',
      name: 'Gaming',
      icon: 'gameController',
      color: 'night',
      builtIn: true,
      roles: [
        PresetRole(role: RoleId.gamepad, settings: {'layout': 'gamepad'}),
        PresetRole(role: RoleId.mic, settings: {'mode': 'ptt'}),
      ],
    ),
    Preset(
      id: 'streaming',
      name: 'Streaming',
      icon: 'broadcast',
      color: 'brick',
      builtIn: true,
      roles: [
        PresetRole(role: RoleId.camera, settings: {'res': 1080, 'fps': 60}),
        PresetRole(role: RoleId.deck),
      ],
    ),
    Preset(
      id: 'presenting',
      name: 'Presenting',
      icon: 'presentationChart',
      color: 'sun',
      builtIn: true,
      roles: [
        PresetRole(role: RoleId.slides, settings: {'buzz_min': 5, 'length_min': 20}),
      ],
    ),
    Preset(
      id: 'drawing',
      name: 'Drawing',
      icon: 'penNib',
      color: 'mist',
      builtIn: true,
      roles: [PresetRole(role: RoleId.draw)],
    ),
    Preset(
      id: 'couch',
      name: 'Couch',
      icon: 'couch',
      color: 'mist',
      builtIn: true,
      roles: [
        PresetRole(role: RoleId.touchpad),
        PresetRole(role: RoleId.pcSound),
      ],
    ),
    Preset(
      id: 'class',
      name: 'Class',
      icon: 'chalkboardTeacher',
      color: 'mist',
      builtIn: true,
      roles: [
        PresetRole(role: RoleId.scan),
        PresetRole(role: RoleId.draw),
      ],
    ),
    Preset(
      id: 'nap_time',
      name: 'Nap time',
      icon: 'baby',
      color: 'mist',
      builtIn: false,
      roles: [
        PresetRole(role: RoleId.watch, settings: {'mode': 'baby'}),
      ],
    ),
  ];

  static CoreState connected({DeviceKind meKind = DeviceKind.android}) {
    final isDesk = meKind.isComputer;
    final me = isDesk
        ? Device(
            id: 'pc-desk',
            name: 'Desk PC',
            kind: meKind,
            link: LinkStatus.connected,
            active: true,
            can: _allPhoneRoles,
          )
        : Device(
            id: 'phone-main',
            name: 'My phone',
            kind: meKind,
            link: LinkStatus.connected,
            active: true,
            battery: 92,
            charging: true,
            pingMs: 28,
            via: 'USB',
            can: _allPhoneRoles,
          );

    return CoreState(
      me: me,
      devices: [
        if (!isDesk) ...[
          Device(
            id: 'pc-desk',
            name: 'Desk PC',
            kind: DeviceKind.windows,
            link: LinkStatus.connected,
            active: true,
            pingMs: 28,
            via: 'Wi-Fi',
            lastSeen: DateTime.utc(2026, 12, 22, 12, 0),
          ),
          Device(
            id: 'pc-mac',
            name: 'MacBook',
            kind: DeviceKind.macos,
            link: LinkStatus.off,
            via: 'Wi-Fi',
            lastSeen: DateTime.utc(2026, 12, 22, 11, 30),
          ),
          Device(
            id: 'pc-linux',
            name: 'Linux box',
            kind: DeviceKind.linux,
            link: LinkStatus.off,
            lastSeen: DateTime.utc(2026, 12, 21, 18, 0),
          ),
        ] else ...[
          Device(
            id: 'phone-main',
            name: 'My phone',
            kind: DeviceKind.android,
            link: LinkStatus.connected,
            active: true,
            battery: 92,
            charging: true,
            pingMs: 28,
            via: 'USB',
            can: _allPhoneRoles,
          ),
        ],
        Device(
          id: 'phone-old',
          name: 'Old phone',
          kind: DeviceKind.android,
          link: LinkStatus.connected,
          battery: 81,
          charging: true,
          pingMs: 31,
          via: 'Wi-Fi',
          can: _allPhoneRoles,
        ),
        Device(
          id: 'tablet-ipad',
          name: 'iPad',
          kind: DeviceKind.ios,
          link: LinkStatus.connected,
          battery: 64,
          via: 'Wi-Fi',
          can: _allPhoneRoles.difference({RoleId.phoneSound, RoleId.phoneScreen}),
        ),
      ],
      found: const [
        FoundDevice(
          id: 'pc-desk',
          name: 'Desk PC',
          kind: DeviceKind.windows,
          addresses: ['192.168.1.10'],
          port: 47110,
          session: 'fake-s1',
        ),
        FoundDevice(
          id: 'pc-mac',
          name: 'MacBook',
          kind: DeviceKind.macos,
          addresses: ['192.168.1.14'],
          port: 47110,
          session: 'fake-s2',
        ),
      ],
      offer: PairOffer(
        link: 'https://qa-p1.github.io/yfph/#p=eyJ2IjoxLCJzIjoiZmFrZSIsIm4iOiJEZXNrIFBDIn0',
        code: '482917',
        expires: DateTime.utc(2026, 12, 22, 12, 5),
      ),
      roles: {
        'phone-main': {
          RoleId.camera: const RoleStatus(
            run: RoleRun.on,
            settings: {
              'lens': 'front',
              'zoom': 1.0,
              'res': 1080,
              'fps': 30,
              'torch': false,
              'mirror': true,
              'rotate': 0,
              'brightness': 0.08,
              'warmth': -0.08,
              'background': 'blur',
              'blur': 0.5,
              'filter': 'warm',
              'follow': true,
            },
            usedBy: 'Zoom',
          ),
          RoleId.mic: const RoleStatus(
            run: RoleRun.on,
            settings: {
              'mode': 'always',
              'muted': false,
              'denoise': true,
              'echo': true,
              'steady': true,
              'monitor': false,
              'bass': 0.16,
              'voice': 0.28,
              'bright': -0.06,
            },
            usedBy: 'Zoom',
          ),
        },
        'phone-old': {
          RoleId.scan: const RoleStatus(run: RoleRun.on, settings: {'tab': 'desk'}),
        },
        'tablet-ipad': {
          RoleId.draw: const RoleStatus(run: RoleRun.off),
          RoleId.screen: const RoleStatus(run: RoleRun.off),
        },
      },
      deck: prototypeDeck(),
      presets: prototypePresets(),
      runningPreset: 'meeting',
      computer: const ComputerInfo(
        frontApp: 'us.zoom.xos',
        frontAppName: 'Zoom',
        volume: 0.64,
        muted: false,
      ),
      setup: const [
        SetupItem(
          id: 'input',
          state: SetupState.ok,
          title: 'Pointer and keys',
          why: 'Lets your phone move the pointer and type.',
        ),
        SetupItem(
          id: 'camera',
          state: SetupState.ok,
          title: 'yfph Camera',
          why: 'Shows your phone camera to Zoom, Meet and OBS.',
        ),
        SetupItem(
          id: 'mic',
          state: SetupState.ok,
          title: 'yfph Mic',
          why: 'Sends your phone mic to calls and games.',
        ),
      ],
    );
  }

  static CoreState empty({DeviceKind meKind = DeviceKind.android}) => CoreState(
    me: Device(
      id: meKind.isComputer ? 'pc-me' : 'phone-me',
      name: meKind.isComputer ? 'This computer' : 'This phone',
      kind: meKind,
      link: LinkStatus.off,
      can: _allPhoneRoles,
    ),
    devices: const [],
    found: const [],
    deck: prototypeDeck(),
    presets: prototypePresets(),
    setup: const [
      SetupItem(
        id: 'camera',
        state: SetupState.needed,
        title: 'yfph Camera',
        why: 'One-time setup so call apps see your phone camera.',
      ),
      SetupItem(
        id: 'mic',
        state: SetupState.needed,
        title: 'yfph Mic',
        why: 'One-time setup so apps can hear your phone mic.',
      ),
    ],
  );

  @override
  CoreState get now => _state;

  @override
  Stream<CoreState> get states async* {
    yield _state;
    yield* _stateController.stream;
  }

  @override
  Stream<CoreEvent> get events => _eventController.stream;

  @override
  Stream<List<double>> levels(RoleId role) {
    final c = _levelControllers.putIfAbsent(role, () => StreamController<List<double>>.broadcast());
    return _prependLatest(c.stream, _synthLevels(role, _tick));
  }

  @override
  Stream<PreviewFrame> preview(String deviceId) {
    final c = _previewControllers.putIfAbsent(
      deviceId,
      () => StreamController<PreviewFrame>.broadcast(),
    );
    return _prependLatest(c.stream, _synthPreview(deviceId, _tick));
  }

  Stream<T> _prependLatest<T>(Stream<T> rest, T first) async* {
    yield first;
    yield* rest;
  }

  void emitState(CoreState next) {
    if (_disposed) return;
    _state = next;
    _stateController.add(next);
  }

  void emitEvent(CoreEvent event) {
    if (_disposed) return;
    _eventController.add(event);
  }

  @override
  Future<void> run(Command c) async {
    recordedCommands.add(c);
    if (delay > Duration.zero) {
      await Future<void>.delayed(delay);
    }
    if (_disposed) return;
    switch (c) {
      case ShowPairing():
        emitState(
          _state.copyWith(
            offer: PairOffer(
              link: 'https://qa-p1.github.io/yfph/#p=eyJ2IjoxLCJzIjoiZmFrZSJ9',
              code: '482917',
              expires: DateTime.now().toUtc().add(const Duration(minutes: 5)),
            ),
          ),
        );
      case HidePairing():
        emitState(_state.copyWith(clearOffer: true));
      case PairWithLink(:final link):
        if (!link.startsWith('https://qa-p1.github.io/yfph/#p=')) {
          throw AppFailure.of(FailureCode.notOurs);
        }
        _pairFakeComputer('Desk PC', DeviceKind.windows);
      case PairWithCode(:final device, :final code):
        if (code != '482917') {
          throw AppFailure.of(FailureCode.wrongCode);
        }
        _pairFakeComputer(device.name, device.kind, id: device.id);
      case UseDevice(:final id):
        emitState(
          _state.copyWith(
            devices: [
              for (final d in _state.devices)
                d.copyWith(active: d.id == id, link: d.id == id ? LinkStatus.connected : d.link),
            ],
          ),
        );
      case RenameDevice(:final id, :final name):
        emitState(
          _state.copyWith(
            me: _state.me.id == id ? _state.me.copyWith(name: name) : _state.me,
            devices: [for (final d in _state.devices) d.id == id ? d.copyWith(name: name) : d],
          ),
        );
      case ForgetDevice(:final id):
        emitState(
          _state.copyWith(
            devices: [
              for (final d in _state.devices)
                if (d.id != id) d,
            ],
          ),
        );
      case RingDevice(:final id):
        emitEvent(RingRequest(fromDeviceId: id));
        emitEvent(const ToastEvent(code: 'ring', message: 'Ringing device'));
      case StartRole(:final phoneId, :final role, :final settings):
        final pid = phoneId.isEmpty ? _defaultPhoneId() : phoneId;
        final nextRoles = _cloneRoles();
        final existing = nextRoles.putIfAbsent(pid, () => {})[role];
        nextRoles[pid]![role] = RoleStatus(
          run: RoleRun.on,
          settings: {...?existing?.settings, ...settings},
          usedBy: existing?.usedBy,
        );
        emitState(_state.copyWith(roles: nextRoles));
      case ChangeRole(:final phoneId, :final role, :final settings):
        final pid = phoneId.isEmpty ? _defaultPhoneId() : phoneId;
        final nextRoles = _cloneRoles();
        final existing =
            nextRoles.putIfAbsent(pid, () => {})[role] ?? const RoleStatus(run: RoleRun.on);
        nextRoles[pid]![role] = existing.copyWith(settings: {...existing.settings, ...settings});
        emitState(_state.copyWith(roles: nextRoles));
      case StopRole(:final phoneId, :final role):
        final pid = phoneId.isEmpty ? _defaultPhoneId() : phoneId;
        final nextRoles = _cloneRoles();
        if (nextRoles[pid]?.containsKey(role) ?? false) {
          nextRoles[pid]![role] = nextRoles[pid]![role]!.copyWith(
            run: RoleRun.off,
            clearUsedBy: true,
          );
        }
        emitState(_state.copyWith(roles: nextRoles));
      case StopAll():
        final nextRoles = <String, Map<RoleId, RoleStatus>>{};
        for (final entry in _state.roles.entries) {
          nextRoles[entry.key] = {
            for (final r in entry.value.entries)
              r.key: r.value.copyWith(run: RoleRun.off, clearUsedBy: true),
          };
        }
        emitState(_state.copyWith(roles: nextRoles, clearRunningPreset: true));
      case SaveDeck(:final deck):
        emitState(_state.copyWith(deck: deck.copyWith(rev: _state.deck.rev + 1)));
      case RunButton(:final id):
        emitEvent(ToastEvent(code: 'deck.run', message: 'Ran button $id'));
      case SavePresets(:final list):
        emitState(_state.copyWith(presets: list));
      case StartPreset(:final id):
        final preset = _state.presets.where((p) => p.id == id).firstOrNull;
        if (preset == null) throw AppFailure.of(FailureCode.notFound);
        final pid = _defaultPhoneId();
        final nextRoles = _cloneRoles();
        final map = nextRoles.putIfAbsent(pid, () => {});
        for (final r in preset.roles) {
          map[r.role] = RoleStatus(run: RoleRun.on, settings: r.settings);
        }
        emitState(_state.copyWith(roles: nextRoles, runningPreset: id));
      case StopPreset():
        emitState(_state.copyWith(clearRunningPreset: true));
      case RunSetup(:final id):
        emitState(
          _state.copyWith(
            setup: [
              for (final s in _state.setup) s.id == id ? s.copyWith(state: SetupState.ok) : s,
            ],
          ),
        );
      case UndoSetup(:final id):
        emitState(
          _state.copyWith(
            setup: [
              for (final s in _state.setup) s.id == id ? s.copyWith(state: SetupState.needed) : s,
            ],
          ),
        );
      case TestSetup(:final id):
        emitEvent(ToastEvent(code: 'setup.test', message: 'Tested $id'));
      case SetVolume(:final v):
        final info = _state.computer ?? const ComputerInfo();
        emitState(_state.copyWith(computer: info.copyWith(volume: v.clamp(0.0, 1.0))));
      case SaveSettings(:final map):
        emitState(_state.copyWith(settings: {..._state.settings, ...map}));
      case Tell(:final topic, :final v, :final to):
        if (topic == 'director') {
          emitState(
            _state.copyWith(
              roles: {
                for (final e in _state.roles.entries)
                  e.key: {
                    for (final r in e.value.entries)
                      r.key: r.key == RoleId.camera
                          ? r.value.copyWith(settings: {...r.value.settings, ...v}..remove('q'))
                          : r.value,
                  },
              },
            ),
          );
        }
        if (topic == 'phone.notes' && v['on'] == true) {
          for (final n in fakeNotes) {
            say('note', n, to);
          }
        }
        final answer = answers[topic]?.call(v);
        if (answer != null) {
          emitEvent(
            ToldEvent(from: to, topic: topic, v: {...answer, if (v['q'] != null) 'q': v['q']}),
          );
        }
      case Quit():
        emitEvent(const ToastEvent(code: 'quit', message: 'Closing yfph'));
      case UnknownCommand():
        break;
    }
  }

  @override
  void input(InputEvent e) {
    recordedInputs.add(e);
  }

  void _pairFakeComputer(String name, DeviceKind kind, {String id = 'pc-desk'}) {
    final exists = _state.devices.any((d) => d.id == id);
    final updated = [
      for (final d in _state.devices)
        d.copyWith(active: d.id == id, link: d.id == id ? LinkStatus.connected : d.link),
      if (!exists)
        Device(
          id: id,
          name: name,
          kind: kind,
          link: LinkStatus.connected,
          active: true,
          pingMs: 24,
          via: 'Wi-Fi',
        ),
    ];
    emitState(_state.copyWith(devices: updated, clearOffer: true));
  }

  String _defaultPhoneId() {
    if (_state.me.kind.isPhone) return _state.me.id;
    return _state.devices.where((d) => d.kind.isPhone).firstOrNull?.id ?? 'phone-main';
  }

  Map<String, Map<RoleId, RoleStatus>> _cloneRoles() => {
    for (final e in _state.roles.entries) e.key: Map<RoleId, RoleStatus>.of(e.value),
  };

  void _startTimers() {
    _levelTimer = Timer.periodic(const Duration(milliseconds: 50), (_) {
      _tick++;
      for (final entry in _levelControllers.entries) {
        if (entry.value.hasListener) {
          entry.value.add(_synthLevels(entry.key, _tick));
        }
      }
    });
    _previewTimer = Timer.periodic(const Duration(milliseconds: 100), (_) {
      for (final entry in _previewControllers.entries) {
        if (entry.value.hasListener) {
          entry.value.add(_synthPreview(entry.key, _tick));
        }
      }
    });
  }

  List<double> _synthLevels(RoleId role, int tick) {
    final seed = role.index * 7 + tick;
    return List<double>.generate(24, (i) {
      final wave = (math.sin((seed + i) * 0.45) + 1) * 0.4 + 0.1;
      return wave.clamp(0.05, 0.95);
    });
  }

  PreviewFrame _synthPreview(String deviceId, int tick) {
    const w = 64;
    const h = 36;
    final bytes = Uint8List(w * h * 4);
    for (var y = 0; y < h; y++) {
      for (var x = 0; x < w; x++) {
        final idx = (y * w + x) * 4;
        bytes[idx] = ((x * 4 + tick * 2) % 256);
        bytes[idx + 1] = ((y * 7 + 40) % 256);
        bytes[idx + 2] = 180;
        bytes[idx + 3] = 255;
      }
    }
    return PreviewFrame(deviceId: deviceId, width: w, height: h, rgba: bytes);
  }

  @override
  Future<void> dispose() async {
    _disposed = true;
    _levelTimer?.cancel();
    _previewTimer?.cancel();
    await _stateController.close();
    await _eventController.close();
    for (final c in _levelControllers.values) {
      await c.close();
    }
    for (final c in _previewControllers.values) {
      await c.close();
    }
  }
}
