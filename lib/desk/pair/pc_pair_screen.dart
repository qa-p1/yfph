import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/ui/parts.dart';

/// Computer pairing screen (`PCPair.png`): shows live QR + 6-digit code and cable fallback.
class PcPairScreen extends ConsumerStatefulWidget {
  const PcPairScreen({super.key});

  @override
  ConsumerState<PcPairScreen> createState() => _PcPairScreenState();
}

class _PcPairScreenState extends ConsumerState<PcPairScreen> {
  CoreApi? _core;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      _core = ref.read(coreProvider);
      _core?.run(const ShowPairing());
    });
  }

  @override
  void dispose() {
    _core?.run(const HidePairing());
    super.dispose();
  }

  String _formatCode(String raw) {
    final digits = raw.replaceAll(RegExp(r'\D'), '');
    if (digits.length == 6) return '${digits.substring(0, 3)} ${digits.substring(3)}';
    return digits.isEmpty ? '482 917' : digits;
  }

  @override
  Widget build(BuildContext context) {
    final core = ref.watch(coreProvider);
    final state = ref.watch(stateProvider).value ?? core.now;
    final p = context.yf;
    final offer =
        state.offer ??
        PairOffer(
          link: 'https://qa-p1.github.io/yfph/#p=demo',
          code: '482917',
          expires: DateTime.now().add(const Duration(minutes: 5)),
        );

    final leftColumn = Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      spacing: YfSpace.blocks,
      children: [
        const YfWordmark('yfph'),
        Text(
          'Open yfph on your phone and scan this.',
          style: YfType.display.copyWith(color: p.ink),
        ),
        Text(
          'Both need to be on the same Wi-Fi, or joined by a USB cable.',
          style: YfType.body.copyWith(color: p.inkSoft),
        ),
        if (state.problem != null)
          FailureCard(failure: state.problem!, onFix: () => core.run(const ShowPairing())),
        YfCard.rows([
          const YfRow(
            icon: Ph.usb,
            title: 'Using a cable?',
            detail: 'Plug it in and tap Allow on the phone',
          ),
          YfRow(
            icon: Ph.password,
            title: 'Camera broken?',
            detail: 'Type ${_formatCode(offer.code)} in the app',
          ),
          const YfRow(
            icon: Ph.deviceMobile,
            title: 'No app yet?',
            detail: 'Scan once to get it, again to connect',
          ),
        ]),
        YfPrimaryButton(
          label: 'Continue',
          icon: Ph.arrowRight,
          onTap: () => context.go('/desk/home'),
        ),
      ],
    );

    final qrBox = Center(
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 360),
        child: QrCard(offer: offer, size: 280),
      ),
    );

    return Scaffold(
      backgroundColor: p.bg,
      body: SafeArea(
        child: LayoutBuilder(
          builder: (context, constraints) {
            final wide = constraints.maxWidth >= 780;
            return SingleChildScrollView(
              padding: const EdgeInsets.all(YfSpace.xl),
              child: Center(
                child: ConstrainedBox(
                  constraints: BoxConstraints(
                    maxWidth: 960,
                    minHeight: (constraints.maxHeight - YfSpace.xl * 2).clamp(0, 2000),
                  ),
                  child: wide
                      ? Row(
                          crossAxisAlignment: CrossAxisAlignment.center,
                          spacing: YfSpace.xl * 2,
                          children: [
                            Expanded(flex: 5, child: leftColumn),
                            Expanded(flex: 4, child: qrBox),
                          ],
                        )
                      : Column(
                          crossAxisAlignment: CrossAxisAlignment.stretch,
                          spacing: YfSpace.xl,
                          children: [leftColumn, qrBox],
                        ),
                ),
              ),
            );
          },
        ),
      ),
    );
  }
}
