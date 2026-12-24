import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/media/snapper.dart';
import 'package:yfph/ui/parts.dart';

/// Takes the one photo of all screens, each showing its mark. Pops with true once they are lined up.
class WallScan extends ConsumerStatefulWidget {
  const WallScan({super.key});

  @override
  ConsumerState<WallScan> createState() => _WallScanState();
}

class _WallScanState extends ConsumerState<WallScan> {
  late final CoreApi _core;
  late final Snapper _camera;
  String? _problem;
  bool _ready = false;
  bool _busy = false;
  double? _sent;

  @override
  void initState() {
    super.initState();
    _core = ref.read(coreProvider);
    _camera = ref.read(snapperProvider);
    unawaited(_open());
  }

  Future<void> _open() async {
    setState(() => _problem = null);
    try {
      await _core.ask('wall.scan', {'on': true});
      await _camera.open();
      if (mounted) setState(() => _ready = true);
    } on AppFailure catch (f) {
      if (mounted) setState(() => _problem = f.message);
    }
  }

  @override
  void dispose() {
    // The others stop showing their marks.
    unawaited(_core.ask('wall.scan', {'on': false}).then<void>((_) {}, onError: (Object _) {}));
    super.dispose();
  }

  Future<void> _shoot() async {
    setState(() {
      _busy = true;
      _problem = null;
    });
    try {
      final photo = await _camera.shoot();
      final file = await sendFile(
        _core,
        photo,
        onDone: (d) => mounted ? setState(() => _sent = d) : null,
      );
      final v = await _core.ask('wall.photo', {'file': file}, '', const Duration(seconds: 40));
      final missing = [for (final m in v['missing'] as List<Object?>? ?? const <Object?>[]) '$m'];
      if (!mounted) return;
      if (missing.isEmpty) {
        Navigator.of(context).pop(true);
        return;
      }
      setState(
        () =>
            _problem = 'Not on the photo: ${missing.join(', ')}. Get all screens in and try again.',
      );
    } on AppFailure catch (f) {
      if (mounted) setState(() => _problem = f.message);
    } finally {
      if (mounted) {
        setState(() {
          _busy = false;
          _sent = null;
        });
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    ref.watch(snapperProvider);
    return Theme(
      data: yfTheme(YfBrand.yfph.dark),
      child: Builder(
        builder: (context) {
          final p = context.yf;
          return Scaffold(
            backgroundColor: p.bg,
            body: SafeArea(
              child: Padding(
                padding: const EdgeInsets.fromLTRB(20, 14, 20, 20),
                child: Column(
                  spacing: YfSpace.blocks,
                  children: [
                    const YfTopBar(title: 'Line them up'),
                    Expanded(
                      child: ClipRRect(
                        borderRadius: BorderRadius.circular(YfRadii.picture),
                        child: ColoredBox(
                          color: p.surface,
                          child: _ready
                              ? _camera.view(fit: BoxFit.contain)
                              : const SizedBox.expand(),
                        ),
                      ),
                    ),
                    Semantics(
                      liveRegion: true,
                      child: Text(
                        _problem ??
                            (_sent != null
                                ? 'Looking for the screens'
                                : 'Get every screen in the picture, straight from the front.'),
                        textAlign: TextAlign.center,
                        style: YfType.body.copyWith(color: _problem == null ? p.inkSoft : p.warn),
                      ),
                    ),
                    YfPrimaryButton(
                      label: _ready || _problem == null ? 'Take the photo' : 'Try again',
                      icon: Ph.camera,
                      busy: _busy,
                      onTap: _ready
                          ? _shoot
                          : _problem == null
                          ? null
                          : _open,
                    ),
                  ],
                ),
              ),
            ),
          );
        },
      ),
    );
  }
}
