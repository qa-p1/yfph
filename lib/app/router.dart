import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/desk/board/pc_board_screen.dart';
import 'package:yfph/desk/cameras/pc_cameras_screen.dart';
import 'package:yfph/desk/deck/pc_deck_screen.dart';
import 'package:yfph/desk/home/pc_home_screen.dart';
import 'package:yfph/desk/input/pc_input_screen.dart';
import 'package:yfph/desk/pair/pc_pair_screen.dart';
import 'package:yfph/desk/phone/pc_phone_screen.dart';
import 'package:yfph/desk/screens/pc_screens_screen.dart';
import 'package:yfph/desk/settings/pc_settings_screen.dart';
import 'package:yfph/desk/sound/pc_sound_screen.dart';
import 'package:yfph/desk/auto/pc_auto_screen.dart';
import 'package:yfph/phone/auto/auto_screen.dart';
import 'package:yfph/phone/avatar/avatar_screen.dart';
import 'package:yfph/phone/bluetooth/bluetooth_screen.dart';
import 'package:yfph/phone/camera/camera_look_screen.dart';
import 'package:yfph/phone/camera/camera_screen.dart';
import 'package:yfph/phone/deck/deck_edit_screen.dart';
import 'package:yfph/phone/deck/deck_screen.dart';
import 'package:yfph/phone/devices/devices_screen.dart';
import 'package:yfph/phone/draw/draw_screen.dart';
import 'package:yfph/phone/gamepad/gamepad_screen.dart';
import 'package:yfph/phone/gamepad/stream_screen.dart';
import 'package:yfph/phone/scan/scan_screen.dart';
import 'package:yfph/phone/screens/extended_screen.dart';
import 'package:yfph/phone/screens/remote_screen.dart';
import 'package:yfph/phone/screens/screens_screen.dart';
import 'package:yfph/phone/home/home_screen.dart';
import 'package:yfph/phone/jog/jog_screen.dart';
import 'package:yfph/phone/keyboard/keyboard_screen.dart';
import 'package:yfph/phone/layouts/layout_edit_screen.dart';
import 'package:yfph/phone/layouts/layouts_screen.dart';
import 'package:yfph/phone/main/main_screen.dart';
import 'package:yfph/phone/mic/mic_screen.dart';
import 'package:yfph/phone/multicam/multicam_screen.dart';
import 'package:yfph/phone/onpc/on_pc_screen.dart';
import 'package:yfph/phone/pair/pair_screen.dart';
import 'package:yfph/phone/party/party_screen.dart';
import 'package:yfph/phone/presets/meeting_screen.dart';
import 'package:yfph/ui/preset_edit.dart';
import 'package:yfph/phone/presets/presets_screen.dart';
import 'package:yfph/phone/prompter/prompter_screen.dart';
import 'package:yfph/phone/roles/roles_screen.dart';
import 'package:yfph/phone/settings/settings_screen.dart';
import 'package:yfph/phone/shoot/shoot_screen.dart';
import 'package:yfph/phone/slides/slides_screen.dart';
import 'package:yfph/phone/sound/sound_screen.dart';
import 'package:yfph/phone/soundboard/soundboard_screen.dart';
import 'package:yfph/phone/stats/stats_screen.dart';
import 'package:yfph/phone/touchpad/touchpad_screen.dart';
import 'package:yfph/phone/voice/voice_screen.dart';
import 'package:yfph/phone/wall/wall_screen.dart';
import 'package:yfph/phone/watch/watch_screen.dart';

/// All phone routes defined by docs/plan.md.
const phoneRoutes = <String>[
  '/welcome',
  '/pair',
  '/home',
  '/roles',
  '/presets',
  '/presets/new',
  '/meeting',
  '/camera',
  '/camera/look',
  '/mic',
  '/touchpad',
  '/keyboard',
  '/deck',
  '/deck/new',
  '/slides',
  '/devices',
  '/settings',
  '/multicam',
  '/prompter',
  '/scan',
  '/avatar',
  '/watch',
  '/shoot',
  '/voice',
  '/soundboard',
  '/dictate',
  '/sound',
  '/jog',
  '/on-pc',
  '/bluetooth',
  '/draw',
  '/gamepad',
  '/wheel',
  '/layouts',
  '/stream',
  '/party',
  '/pads',
  '/screens',
  '/extended',
  '/remote',
  '/wall',
  '/stats',
  '/tv',
  '/access',
  '/auto',
];

/// All computer routes defined by docs/plan.md.
const deskRoutes = <String>[
  '/desk/pair',
  '/desk/home',
  '/desk/cameras',
  '/desk/sound',
  '/desk/screens',
  '/desk/deck',
  '/desk/input',
  '/desk/phone',
  '/desk/auto',
  '/desk/settings',
];

/// Computes the initial route from current [CoreState].
String initialRouteFor(CoreState state, {bool? isDesktop}) {
  final desk = isDesktop ?? state.me.kind.isComputer;
  if (desk) {
    return state.devices.isEmpty ? '/desk/pair' : '/desk/home';
  }
  return state.devices.isEmpty ? '/welcome' : '/home';
}

GoRouter createRouter(CoreState initialState, {String? initialLocation, bool? isDesktop}) {
  final start = initialLocation ?? initialRouteFor(initialState, isDesktop: isDesktop);
  return GoRouter(
    initialLocation: start,
    routes: [
      GoRoute(path: '/welcome', builder: (_, _) => const MainScreen()),
      GoRoute(path: '/pair', builder: (_, _) => const PairScreen()),
      GoRoute(path: '/home', builder: (_, _) => const HomeScreen()),
      GoRoute(path: '/roles', builder: (_, _) => const RolesScreen()),
      GoRoute(path: '/presets', builder: (_, _) => const PresetsScreen()),
      GoRoute(
        path: '/presets/:id',
        builder: (_, s) => PresetEditScreen(presetId: s.pathParameters['id'] ?? 'new'),
      ),
      GoRoute(path: '/meeting', builder: (_, _) => const MeetingScreen()),
      GoRoute(path: '/camera', builder: (_, _) => const CameraScreen()),
      GoRoute(path: '/camera/look', builder: (_, _) => const CameraLookScreen()),
      GoRoute(path: '/mic', builder: (_, _) => const MicScreen()),
      GoRoute(path: '/touchpad', builder: (_, _) => const TouchpadScreen()),
      GoRoute(path: '/keyboard', builder: (_, _) => const KeyboardScreen()),
      GoRoute(path: '/deck', builder: (_, _) => const DeckScreen()),
      GoRoute(
        path: '/deck/:id',
        builder: (_, s) => DeckEditScreen(
          buttonId: s.pathParameters['id'] ?? 'new',
          page: s.uri.queryParameters['page'],
          folder: s.uri.queryParameters['folder'],
        ),
      ),
      GoRoute(path: '/slides', builder: (_, _) => const SlidesScreen()),
      GoRoute(path: '/devices', builder: (_, _) => const DevicesScreen()),
      GoRoute(path: '/settings', builder: (_, _) => const SettingsScreen()),
      GoRoute(path: '/multicam', builder: (_, _) => const MulticamScreen()),
      GoRoute(path: '/prompter', builder: (_, _) => const PrompterScreen()),
      GoRoute(path: '/scan', builder: (_, _) => const ScanScreen()),
      GoRoute(path: '/avatar', builder: (_, _) => const AvatarScreen()),
      GoRoute(path: '/watch', builder: (_, _) => const WatchScreen()),
      GoRoute(path: '/shoot', builder: (_, _) => const ShootScreen()),
      GoRoute(path: '/voice', builder: (_, _) => const VoiceScreen()),
      GoRoute(path: '/soundboard', builder: (_, _) => const SoundboardScreen()),
      GoRoute(
        path: '/dictate',
        builder: (_, _) => const _PlaceholderScreen(title: 'Dictate', alwaysDark: true),
      ),
      GoRoute(path: '/sound', builder: (_, _) => const SoundScreen()),
      GoRoute(path: '/jog', builder: (_, _) => const JogScreen()),
      GoRoute(path: '/on-pc', builder: (_, _) => const OnPcScreen()),
      GoRoute(path: '/bluetooth', builder: (_, _) => const BluetoothScreen()),
      GoRoute(path: '/draw', builder: (_, _) => const DrawScreen()),
      GoRoute(
        path: '/gamepad',
        builder: (_, s) => GamepadScreen(layoutId: s.uri.queryParameters['layout'] ?? 'gamepad'),
      ),
      GoRoute(
        path: '/wheel',
        builder: (_, _) => const GamepadScreen(layoutId: 'wheel'),
      ),
      GoRoute(path: '/layouts', builder: (_, _) => const LayoutsScreen()),
      GoRoute(
        path: '/layouts/:id',
        builder: (_, s) => LayoutEditScreen(id: s.pathParameters['id'] ?? 'gamepad'),
      ),
      GoRoute(path: '/stream', builder: (_, _) => const StreamScreen()),
      GoRoute(path: '/party', builder: (_, _) => const PartyScreen()),
      GoRoute(
        path: '/pads',
        builder: (_, _) => const _PlaceholderScreen(title: 'Music pads', alwaysDark: true),
      ),
      GoRoute(path: '/screens', builder: (_, _) => const ScreensScreen()),
      GoRoute(path: '/extended', builder: (_, _) => const ExtendedScreen()),
      GoRoute(path: '/remote', builder: (_, _) => const RemoteScreen()),
      GoRoute(path: '/wall', builder: (_, _) => const WallScreen()),
      GoRoute(path: '/stats', builder: (_, _) => const StatsScreen()),
      GoRoute(
        path: '/tv',
        builder: (_, _) => const _PlaceholderScreen(title: 'TV remote', alwaysDark: true),
      ),
      GoRoute(
        path: '/access',
        builder: (_, _) => const _PlaceholderScreen(title: 'Easy control'),
      ),
      GoRoute(path: '/auto', builder: (_, _) => const AutoScreen()),
      GoRoute(
        path: '/auto/:id',
        builder: (_, s) => AutoEditScreen(id: s.pathParameters['id'] ?? 'new'),
      ),
      GoRoute(path: '/desk/board', builder: (_, _) => const PcBoardScreen()),
      GoRoute(path: '/desk/pair', builder: (_, _) => const PcPairScreen()),
      ShellRoute(
        builder: (context, state, child) => _DeskFrame(location: state.uri.path, child: child),
        routes: [
          GoRoute(path: '/desk/home', builder: (_, _) => const PcHomeScreen()),
          GoRoute(path: '/desk/cameras', builder: (_, _) => const PcCamerasScreen()),
          GoRoute(path: '/desk/sound', builder: (_, _) => const PcSoundScreen()),
          GoRoute(path: '/desk/screens', builder: (_, _) => const PcScreensScreen()),
          GoRoute(
            path: '/desk/presets/:id',
            builder: (_, s) => PresetEditScreen(presetId: s.pathParameters['id'] ?? 'new'),
          ),
          GoRoute(path: '/desk/deck', builder: (_, _) => const PcDeckScreen()),
          GoRoute(path: '/desk/input', builder: (_, _) => const PcInputScreen()),
          GoRoute(path: '/desk/phone', builder: (_, _) => const PcPhoneScreen()),
          GoRoute(path: '/desk/auto', builder: (_, _) => const PcAutoScreen()),
          GoRoute(path: '/desk/settings', builder: (_, _) => const PcSettingsScreen()),
        ],
      ),
    ],
  );
}

class _DeskFrame extends ConsumerWidget {
  const _DeskFrame({required this.location, required this.child});

  final String location;
  final Widget child;

  static const _items = <(String, YfNavItem)>[
    ('/desk/home', YfNavItem(Ph.house, 'Home')),
    ('/desk/cameras', YfNavItem(Ph.videoCamera, 'Cameras')),
    ('/desk/sound', YfNavItem(Ph.microphone, 'Sound')),
    ('/desk/screens', YfNavItem(Ph.monitor, 'Screens')),
    ('/desk/deck', YfNavItem(Ph.squaresFour, 'Deck')),
    ('/desk/input', YfNavItem(Ph.keyboard, 'Keys and mouse')),
    ('/desk/phone', YfNavItem(Ph.deviceMobile, 'Phone')),
    ('/desk/auto', YfNavItem(Ph.lightning, 'Automations')),
    ('/desk/settings', YfNavItem(Ph.gearSix, 'Settings')),
  ];

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final state = ref.watch(stateProvider).value ?? ref.watch(coreProvider).now;
    final idx = _items.indexWhere((e) => location.startsWith(e.$1));
    final phones = state.devices.where((d) => d.kind.isPhone).take(2).toList();
    return Material(
      color: context.yf.bg,
      child: YfShell(
        name: 'yfph',
        live: state.anyRoleLive,
        items: [for (final e in _items) e.$2],
        index: idx < 0 ? 0 : idx,
        onSelect: (i) => context.go(_items[i].$1),
        footer: YfCard(
          padding: const EdgeInsets.all(YfSpace.m),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            spacing: YfSpace.s,
            children: [
              for (final d in phones)
                Row(
                  spacing: YfSpace.s,
                  children: [
                    Icon(Ph.deviceMobile, size: 18, color: context.yf.accentText),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Text(
                            d.name,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: YfType.strong.copyWith(color: context.yf.ink),
                          ),
                          Text(
                            [if (d.battery != null) '${d.battery}%', ?d.via].join(', '),
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: YfType.caption.copyWith(color: context.yf.inkSoft),
                          ),
                        ],
                      ),
                    ),
                  ],
                ),
              YfQuietButton(
                label: 'Add a device',
                icon: Ph.plus,
                onTap: () => context.go('/desk/pair'),
              ),
            ],
          ),
        ),
        child: child,
      ),
    );
  }
}

class _PlaceholderScreen extends ConsumerWidget {
  const _PlaceholderScreen({required this.title, this.alwaysDark = false});

  final String title;
  final bool alwaysDark;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final core = ref.watch(coreProvider);
    final state = ref.watch(stateProvider).value ?? core.now;
    final body = YfPage(
      title: title,

      children: [
        YfCard(
          child: YfRow(
            icon: Ph.cpu,
            title: state.me.name,
            detail: '${state.devices.length} paired devices',
          ),
        ),
        if (state.anyRoleLive)
          YfQuietButton(
            label: 'Stop all',
            icon: Ph.stop,
            danger: true,
            onTap: () => core.run(const StopAll()),
          ),
      ],
    );
    if (!alwaysDark) return body;
    return Theme(data: yfTheme(YfBrand.yfph.dark), child: body);
  }
}
