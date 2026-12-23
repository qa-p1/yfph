import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/app/duties.dart';
import 'package:yfph/app/quiet_binding.dart';
import 'package:yfph/app/router.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/desk/tray/desk_window.dart';
import 'package:yfph/desk/tray/tray_popup.dart';
import 'package:yfph/ui/kept.dart';
import 'package:yfph/ui/one_hand.dart';

class YfphApp extends ConsumerStatefulWidget {
  const YfphApp({super.key, this.initialLocation, this.isDesktop, this.themeMode});

  final String? initialLocation;
  final bool? isDesktop;

  /// Null follows the settings.
  final ThemeMode? themeMode;

  @override
  ConsumerState<YfphApp> createState() => _YfphAppState();
}

class _YfphAppState extends ConsumerState<YfphApp> {
  GoRouter? _router;
  final _messenger = GlobalKey<ScaffoldMessengerState>();
  late final DeskWindow? _window = ref.read(deskWindowProvider);
  StreamSubscription<String>? _pages;

  @override
  void initState() {
    super.initState();
    _pages = _window?.pages.stream.listen((page) => _router?.go(page));
  }

  @override
  void dispose() {
    unawaited(_pages?.cancel());
    _router?.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final core = ref.watch(coreProvider);
    _router ??= createRouter(
      core.now,
      initialLocation: widget.initialLocation,
      isDesktop: widget.isDesktop,
    );
    YfphBinding.haptics = ref.kept('haptics', true);
    YfphBinding.steady = ref.kept('steady', false);
    final hand = core.now.me.kind.isPhone ? ref.kept('one_hand', '') : '';
    final bigger = switch (ref.kept('text_size', 'normal')) {
      'large' => 1.15,
      'larger' => 1.35,
      _ => 1.0,
    };
    return MaterialApp.router(
      scaffoldMessengerKey: _messenger,
      builder: (context, child) {
        Widget page = Duties(
          messenger: _messenger,
          seen: _window == null ? null : () => _window.seen && !_window.panel.value,
          navigator: _router?.routerDelegate.navigatorKey,
          open: (page) {
            final r = _router;
            if (r == null) return;
            final now = r.routerDelegate.currentConfiguration.last.matchedLocation;
            if (page.isEmpty) {
              if (now == '/desk/board') r.canPop() ? r.pop() : r.go('/desk/home');
            } else if (now != '/$page') {
              unawaited(r.push('/$page'));
            }
          },
          child: child ?? const SizedBox.shrink(),
        );
        if (_window case final window?) {
          // The panel at the tray is the same window, small. What was open stays behind it.
          page = ValueListenableBuilder(
            valueListenable: window.panel,
            child: page,
            builder: (_, small, page) => Stack(
              fit: StackFit.expand,
              children: [
                Offstage(offstage: small, child: page),
                if (small) Overlay.wrap(child: TrayPopup(onOpen: window.show)),
              ],
            ),
          );
        }
        if (core.now.me.kind.isPhone) {
          page = OneHand(side: hand, onSide: (s) => ref.keep('one_hand', s), child: page);
        }
        if (bigger == 1.0) return page;
        final media = MediaQuery.of(context);
        return MediaQuery(
          data: media.copyWith(
            textScaler: TextScaler.linear(media.textScaler.scale(16) / 16 * bigger),
          ),
          child: page,
        );
      },
      title: 'yfph',
      debugShowCheckedModeBanner: false,
      theme: yfTheme(YfBrand.yfph.light),
      darkTheme: yfTheme(YfBrand.yfph.dark),
      themeMode:
          widget.themeMode ??
          switch (ref.kept('theme', 'system')) {
            'light' => ThemeMode.light,
            'dark' => ThemeMode.dark,
            _ => ThemeMode.system,
          },
      routerConfig: _router,
    );
  }
}
