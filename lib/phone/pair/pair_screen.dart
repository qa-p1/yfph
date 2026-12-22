import 'dart:async';

import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/ui/parts.dart';

enum PairTab { scan, usb, code }

/// Pairing screen (`Pair.png`, always dark) supporting QR scan, USB cable, and 6-digit code.
class PairScreen extends ConsumerStatefulWidget {
  const PairScreen({
    super.key,
    this.initialTab = PairTab.scan,
    this.cameraAllowed = true,
    this.cameraViewBuilder,
    this.notFoundTimeout = const Duration(seconds: 6),
  });

  final PairTab initialTab;
  final bool cameraAllowed;
  final Widget Function(BuildContext, void Function(String code) onScan)? cameraViewBuilder;
  final Duration notFoundTimeout;

  @override
  ConsumerState<PairScreen> createState() => _PairScreenState();
}

class _PairScreenState extends ConsumerState<PairScreen> {
  late PairTab _tab;
  late bool _cameraAllowed;
  bool _permissionRequested = false;
  bool _busy = false;
  bool _pairedSuccess = false;
  bool _timedOutSearch = false;
  AppFailure? _failure;
  FoundDevice? _selectedDevice;
  final _digits = List<TextEditingController>.generate(6, (_) => TextEditingController());
  final _focusNodes = List<FocusNode>.generate(6, (_) => FocusNode());
  Timer? _searchTimer;

  @override
  void initState() {
    super.initState();
    _cameraAllowed = widget.cameraAllowed;
    _tab = _cameraAllowed ? widget.initialTab : PairTab.code;
    _searchTimer = Timer(widget.notFoundTimeout, () {
      if (mounted) setState(() => _timedOutSearch = true);
    });
  }

  @override
  void dispose() {
    _searchTimer?.cancel();
    for (final c in _digits) {
      c.dispose();
    }
    for (final f in _focusNodes) {
      f.dispose();
    }
    super.dispose();
  }

  Future<void> _submitLink(String link) async {
    if (_busy) return;
    setState(() {
      _busy = true;
      _failure = null;
    });
    try {
      await ref.read(coreProvider).run(PairWithLink(link));
      await _finishSuccess();
    } on AppFailure catch (e) {
      if (mounted) setState(() => _failure = e);
    } catch (_) {
      if (mounted) setState(() => _failure = AppFailure.of(FailureCode.unknown));
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _submitCode(List<FoundDevice> found) async {
    final code = _digits.map((c) => c.text).join();
    if (code.length != 6 || _busy) return;
    final target = _selectedDevice ?? (found.length == 1 ? found.first : null);
    if (target == null) {
      setState(
        () => _failure = AppFailure.of(
          FailureCode.notFound,
          message: 'Pick a computer under Found nearby first.',
        ),
      );
      return;
    }
    setState(() {
      _busy = true;
      _failure = null;
    });
    try {
      await ref.read(coreProvider).run(PairWithCode(target, code));
      await _finishSuccess();
    } on AppFailure catch (e) {
      if (mounted) setState(() => _failure = e);
    } catch (_) {
      if (mounted) setState(() => _failure = AppFailure.of(FailureCode.unknown));
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _finishSuccess() async {
    if (!mounted) return;
    setState(() => _pairedSuccess = true);
    await Future<void>.delayed(const Duration(milliseconds: 350));
    if (mounted) context.go('/home');
  }

  void _onDigitChanged(int index, String value, List<FoundDevice> found) {
    final clean = value.replaceAll(RegExp(r'\D'), '');
    if (clean.length > 1) {
      for (var i = 0; i < 6; i++) {
        _digits[i].text = i < clean.length ? clean[i] : '';
      }
      if (clean.length >= 6) {
        _focusNodes[5].unfocus();
        _submitCode(found);
      } else {
        _focusNodes[clean.length].requestFocus();
      }
      return;
    }
    _digits[index].text = clean;
    if (clean.isNotEmpty && index < 5) {
      _focusNodes[index + 1].requestFocus();
    } else if (clean.isEmpty && index > 0) {
      _focusNodes[index - 1].requestFocus();
    }
    if (_digits.every((c) => c.text.length == 1)) {
      _submitCode(found);
    }
  }

  @override
  Widget build(BuildContext context) {
    final core = ref.watch(coreProvider);
    final state = ref.watch(stateProvider).value ?? core.now;
    final found = state.found;
    if (_selectedDevice == null && found.length == 1) {
      _selectedDevice = found.first;
    }

    return Theme(
      data: yfTheme(YfBrand.yfph.dark),
      child: Builder(
        builder: (context) {
          final p = context.yf;
          return YfPage(
            title: 'Connect a computer',
            children: [
              YfSegmented<PairTab>(
                values: PairTab.values,
                labels: const ['Scan', 'USB cable', 'Type code'],
                value: _tab,
                onChanged: (next) {
                  setState(() {
                    _tab = next;
                    _failure = null;
                  });
                },
              ),
              if (_failure != null)
                FailureCard(
                  failure: _failure!,
                  onFix: () {
                    final code = _failure!.code;
                    setState(() => _failure = null);
                    if (code == FailureCode.notFound) {
                      context.push('/settings');
                    }
                  },
                ),
              if (_pairedSuccess)
                YfCard(
                  progress: 1.0,
                  child: const YfRow(
                    icon: Ph.checkCircle,
                    title: 'Connected',
                    detail: 'Opening yfph…',
                  ),
                )
              else
                switch (_tab) {
                  PairTab.scan => _buildScanCard(context, p),
                  PairTab.usb => _buildUsbCard(context, p),
                  PairTab.code => _buildCodeCard(context, p, found),
                },
              YfSection('Found nearby', note: found.isEmpty ? null : '${found.length}'),
              if (found.isEmpty)
                YfCard(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    spacing: YfSpace.m,
                    children: [
                      YfRow(
                        icon: Ph.wifiHigh,
                        title: _timedOutSearch
                            ? 'Nothing found'
                            : 'Looking for computers on this Wi-Fi',
                        detail: _timedOutSearch
                            ? 'Check that both are on the same Wi-Fi.'
                            : 'Open yfph on your computer and show the pairing code.',
                      ),
                      if (_timedOutSearch)
                        YfQuietButton(
                          label: 'Help and fixes',
                          icon: Ph.question,
                          onTap: () => context.push('/settings'),
                        ),
                    ],
                  ),
                )
              else
                YfCard.rows([
                  for (final d in found)
                    YfRow(
                      icon: d.kind == DeviceKind.macos ? Ph.laptop : Ph.monitor,
                      title: d.name,
                      detail: '${_kindName(d.kind)}, same Wi-Fi',
                      trailing: _selectedDevice?.id == d.id
                          ? const YfPill('Chosen', accent: true)
                          : null,
                      onTap: () {
                        setState(() {
                          _selectedDevice = d;
                          _tab = PairTab.code;
                          _failure = null;
                        });
                      },
                    ),
                ]),
              Row(
                spacing: YfSpace.s,
                children: [
                  Icon(Ph.lockSimple, size: 16, color: p.accentText),
                  Expanded(
                    child: Text(
                      'Encrypted. Pair once and it reconnects by itself.',
                      style: YfType.caption.copyWith(color: p.inkSoft),
                    ),
                  ),
                ],
              ),
            ],
          );
        },
      ),
    );
  }

  Widget _buildScanCard(BuildContext context, YfPalette p) {
    if (!_cameraAllowed) {
      return YfCard(
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          spacing: YfSpace.m,
          children: [
            const YfRow(
              icon: Ph.camera,
              title: 'Camera permission needed',
              detail: 'yfph uses your camera to read the code shown on your computer.',
            ),
            YfPrimaryButton(
              label: _permissionRequested ? 'Use Type code instead' : 'Allow camera',
              icon: Ph.camera,
              onTap: () {
                if (_permissionRequested) {
                  setState(() => _tab = PairTab.code);
                } else {
                  setState(() {
                    _permissionRequested = true;
                    _cameraAllowed = true;
                  });
                }
              },
            ),
          ],
        ),
      );
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.m,
      children: [
        YfCard(
          padding: const EdgeInsets.all(YfSpace.xl),
          child: AspectRatio(
            aspectRatio: 0.92,
            child: ClipRRect(
              borderRadius: BorderRadius.circular(YfRadii.card),
              child: widget.cameraViewBuilder != null
                  ? widget.cameraViewBuilder!(context, _submitLink)
                  : Container(
                      color: p.raised,
                      alignment: Alignment.center,
                      padding: const EdgeInsets.all(YfSpace.xl),
                      child: Stack(
                        alignment: Alignment.center,
                        children: [
                          QrCard(
                            offer: PairOffer(
                              link: 'https://qa-p1.github.io/yfph/#p=eyJ2IjoxLCJzIjoiZmFrZSJ9',
                              code: '482917',
                              expires: DateTime.utc(2026, 12, 22, 12, 5),
                            ),
                            size: 168,
                            label: 'QR scanner viewfinder',
                          ),
                          Positioned.fill(
                            child: IgnorePointer(
                              child: CustomPaint(painter: _ScannerCornersPainter(p.accent)),
                            ),
                          ),
                        ],
                      ),
                    ),
            ),
          ),
        ),
        Text(
          'Point at the code in yfph on your computer',
          textAlign: TextAlign.center,
          style: YfType.strong.copyWith(color: p.ink),
        ),
      ],
    );
  }

  Widget _buildUsbCard(BuildContext context, YfPalette p) {
    return YfCard(
      progress: _busy ? null : 0.35,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          const YfRow(
            icon: Ph.usb,
            title: 'Waiting for the cable',
            detail: 'Plug in a USB cable and turn on USB tethering or tap Allow on this phone.',
          ),
          Text(
            'Wired links give the lowest delay for webcam, second screen and gamepad.',
            style: YfType.caption.copyWith(color: p.inkSoft),
          ),
        ],
      ),
    );
  }

  Widget _buildCodeCard(BuildContext context, YfPalette p, List<FoundDevice> found) {
    return YfCard(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.l,
        children: [
          Text(
            _selectedDevice != null
                ? 'Type the six digits shown on ${_selectedDevice!.name}'
                : 'Type the six digits shown on your computer',
            style: YfType.strong.copyWith(color: p.ink),
          ),
          Row(
            spacing: YfSpace.s,
            children: [
              for (var i = 0; i < 6; i++)
                Expanded(
                  child: Semantics(
                    label: 'Digit ${i + 1} of 6',
                    child: TextField(
                      key: ValueKey('pair_digit_$i'),
                      controller: _digits[i],
                      focusNode: _focusNodes[i],
                      textAlign: TextAlign.center,
                      keyboardType: TextInputType.number,
                      style: YfType.heading.copyWith(color: p.ink),
                      inputFormatters: [FilteringTextInputFormatter.digitsOnly],
                      decoration: const InputDecoration(
                        contentPadding: EdgeInsets.symmetric(vertical: YfSpace.m),
                      ),
                      onChanged: (v) => _onDigitChanged(i, v, found),
                    ),
                  ),
                ),
            ],
          ),
          YfPrimaryButton(
            label: 'Pair with code',
            icon: Ph.plug,
            busy: _busy,
            onTap: _digits.every((c) => c.text.length == 1) ? () => _submitCode(found) : null,
          ),
        ],
      ),
    );
  }

  String _kindName(DeviceKind kind) => switch (kind) {
    DeviceKind.windows => 'Windows',
    DeviceKind.macos => 'Mac',
    DeviceKind.linux => 'Linux',
    DeviceKind.android => 'Android',
    DeviceKind.ios => 'iOS',
  };
}

class _ScannerCornersPainter extends CustomPainter {
  const _ScannerCornersPainter(this.color);

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final paint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = 5
      ..strokeCap = StrokeCap.round;
    const m = 12.0;
    const len = 30.0;
    // Top-left
    canvas.drawPath(
      Path()
        ..moveTo(m, m + len)
        ..lineTo(m, m)
        ..lineTo(m + len, m),
      paint,
    );
    // Top-right
    canvas.drawPath(
      Path()
        ..moveTo(size.width - m - len, m)
        ..lineTo(size.width - m, m)
        ..lineTo(size.width - m, m + len),
      paint,
    );
    // Bottom-left
    canvas.drawPath(
      Path()
        ..moveTo(m, size.height - m - len)
        ..lineTo(m, size.height - m)
        ..lineTo(m + len, size.height - m),
      paint,
    );
    // Bottom-right
    canvas.drawPath(
      Path()
        ..moveTo(size.width - m - len, size.height - m)
        ..lineTo(size.width - m, size.height - m)
        ..lineTo(size.width - m, size.height - m - len),
      paint,
    );
  }

  @override
  bool shouldRepaint(_ScannerCornersPainter old) => old.color != color;
}
