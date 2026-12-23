import 'dart:async';
import 'dart:convert';

import 'package:app_settings/app_settings.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/cable.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/ui/parts.dart';
import 'package:yfph/ui/qr_view.dart';

enum PairTab { scan, usb, code }

/// Pairing screen (`Pair.png`, always dark) supporting QR scan, USB cable, and 6-digit code.
class PairScreen extends ConsumerStatefulWidget {
  const PairScreen({
    super.key,
    this.initialTab = PairTab.scan,
    this.cable = const Cable(),
    this.notFoundTimeout = const Duration(seconds: 6),
  });

  final PairTab initialTab;
  final Cable cable;
  final Duration notFoundTimeout;

  @override
  ConsumerState<PairScreen> createState() => _PairScreenState();
}

class _PairScreenState extends ConsumerState<PairScreen> {
  late PairTab _tab = widget.initialTab;
  bool _busy = false;
  bool _asking = false;
  bool _pairedSuccess = false;
  bool _timedOutSearch = false;
  AppFailure? _failure;
  FoundDevice? _selectedDevice;
  final _code = GlobalKey<CodeFieldState>();

  /// Null while no cable is in.
  List<FoundDevice>? _onCable;
  Timer? _cableTimer;
  Timer? _searchTimer;

  @override
  void initState() {
    super.initState();
    _searchTimer = Timer(widget.notFoundTimeout, () {
      if (mounted) setState(() => _timedOutSearch = true);
    });
    _cableTimer = Timer.periodic(const Duration(seconds: 1), (_) => _lookForCable());
  }

  @override
  void dispose() {
    _searchTimer?.cancel();
    _cableTimer?.cancel();
    super.dispose();
  }

  Future<void> _lookForCable() async {
    if (_tab != PairTab.usb) return;
    final got = await widget.cable.look(ref.read(coreProvider).now.found);
    if (!mounted || _tab != PairTab.usb) return;
    setState(() {
      _onCable = got;
      if (got != null && got.isNotEmpty) {
        _selectedDevice = got.first;
        _tab = PairTab.code;
      }
    });
  }

  Future<void> _submitLink(String link) async {
    if (_busy || _asking) return;
    final name = _nameIn(link);
    // A code that is not from yfph goes on, to be refused with the reason.
    if (name != null && ref.keptNow('ask_new', true)) {
      _asking = true;
      final yes = await ask(
        context,
        title: 'Connect to $name?',
        detail: 'It can then use what you switch on here: camera, mic, mouse and more.',
        yes: 'Connect',
      );
      _asking = false;
      if (!yes || !mounted) return;
    }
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

  /// The computer's name, which its code carries.
  static String? _nameIn(String link) {
    final at = link.indexOf('#p=');
    if (at < 0) return null;
    try {
      final v = jsonDecode(
        utf8.decode(base64Url.decode(base64Url.normalize(link.substring(at + 3)))),
      );
      return v is Map ? v['n'] as String? : null;
    } on FormatException {
      return null;
    }
  }

  Future<void> _submitCode(String code, List<FoundDevice> found) async {
    if (_busy) return;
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
      if (mounted) {
        setState(() => _failure = e);
        _code.currentState?.clear();
      }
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

  Widget _buildScanCard(BuildContext context, YfPalette p) => Column(
    crossAxisAlignment: CrossAxisAlignment.stretch,
    spacing: YfSpace.m,
    children: [
      YfCard(
        color: p.raised,
        padding: const EdgeInsets.all(YfSpace.xl),
        child: AspectRatio(
          aspectRatio: 0.97,
          child: ClipRRect(
            borderRadius: BorderRadius.circular(YfRadii.quiet),
            child: Stack(
              fit: StackFit.expand,
              children: [
                ref.watch(qrViewProvider)(
                  onCode: _submitLink,
                  onRefused: () => setState(() => _tab = PairTab.code),
                ),
                IgnorePointer(child: CustomPaint(painter: _ScannerCornersPainter(p.accent))),
              ],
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

  Widget _buildUsbCard(BuildContext context, YfPalette p) {
    final ios = ref.read(coreProvider).now.me.kind == DeviceKind.ios;
    final cable = _onCable != null;
    final steps = ios
        ? const [
            'Plug this iPhone into the computer.',
            'If it asks, tap Trust on the iPhone.',
            'Turn on Personal Hotspot in Settings, so that the two can talk over the cable.',
            'Open yfph on the computer.',
          ]
        : const [
            'Plug this phone into the computer.',
            'Turn on USB tethering, so that the two can talk over the cable.',
            'Open yfph on the computer.',
          ];
    return YfCard(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          YfRow(
            icon: cable ? Ph.checkCircle : Ph.usb,
            title: cable ? 'The cable works' : 'Waiting for the cable',
            detail: cable
                ? 'Open yfph on the computer now.'
                : 'It goes on by itself when the cable is in.',
          ),
          for (final (i, s) in steps.indexed)
            Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              spacing: YfSpace.m,
              children: [
                Text('${i + 1}', style: YfType.number.copyWith(color: p.accentText)),
                Expanded(
                  child: Text(s, style: YfType.body.copyWith(color: p.ink)),
                ),
              ],
            ),
          if (!cable)
            YfQuietButton(
              label: ios ? 'Open settings' : 'Open tethering settings',
              icon: Ph.gear,
              onTap: () => AppSettings.openAppSettings(
                type: ios ? AppSettingsType.settings : AppSettingsType.hotspot,
              ),
            ),
          Text(
            'A cable has the shortest delay for the webcam, the second screen and games.',
            style: YfType.caption.copyWith(color: p.inkSoft),
          ),
        ],
      ),
    );
  }

  Widget _buildCodeCard(BuildContext context, YfPalette p, List<FoundDevice> found) => YfCard(
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.l,
      children: [
        Text(
          'Type the six digits shown on ${_selectedDevice?.name ?? 'your computer'}',
          style: YfType.strong.copyWith(color: p.ink),
        ),
        CodeField(
          key: _code,
          enabled: !_busy,
          onFull: (code) => _submitCode(code, ref.read(coreProvider).now.found),
        ),
        if (_busy) const LinearProgressIndicator(),
      ],
    ),
  );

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
