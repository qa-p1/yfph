import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/app/router.dart';
import 'package:yfph/core/core_api.dart';

class YfphApp extends ConsumerStatefulWidget {
  const YfphApp({
    super.key,
    this.initialLocation,
    this.isDesktop,
    this.themeMode = ThemeMode.system,
  });

  final String? initialLocation;
  final bool? isDesktop;
  final ThemeMode themeMode;

  @override
  ConsumerState<YfphApp> createState() => _YfphAppState();
}

class _YfphAppState extends ConsumerState<YfphApp> {
  GoRouter? _router;

  @override
  void dispose() {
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
    return MaterialApp.router(
      title: 'yfph',
      debugShowCheckedModeBanner: false,
      theme: yfTheme(YfBrand.yfph.light),
      darkTheme: yfTheme(YfBrand.yfph.dark),
      themeMode: widget.themeMode,
      routerConfig: _router,
    );
  }
}
