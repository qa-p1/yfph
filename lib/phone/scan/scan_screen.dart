import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart' show HapticFeedback;
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wakelock_plus/wakelock_plus.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/code_meaning.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/media/pages.dart';
import 'package:yfph/media/snapper.dart';
import 'package:yfph/phone/scan/page_outline.dart';
import 'package:yfph/phone/scan/pages_sheet.dart';
import 'package:yfph/ui/parts.dart';
import 'package:yfph/ui/qr_view.dart';
import 'package:yfph/ui/screen_parts.dart';

enum _Tab { desk, page, text, code }

/// Document camera (`Scan.png`, always dark).
class ScanScreen extends ConsumerStatefulWidget {
  const ScanScreen({super.key});

  @override
  ConsumerState<ScanScreen> createState() => _ScanScreenState();
}

class _ScanScreenState extends ConsumerState<ScanScreen> with WidgetsBindingObserver {
  late final CoreApi _core;
  late final Snapper _camera;
  late final PageTools _tools;
  final _steady = SteadyPage();
  _Tab _tab = _Tab.page;

  /// The camera is open and shows its picture.
  bool _open = false;
  bool _torch = false;
  bool _busy = false;
  double? _sent;
  String? _problem;

  /// What was just done, until the next thing.
  String? _done;
  String? _savedAt;
  String? _text;
  List<double>? _corners;

  /// While a corner is under the finger, or when the person placed them.
  List<double>? _placed;
  CodeMeaning? _code;
  Timer? _next;
  bool _away = false;

  @override
  void initState() {
    super.initState();
    _core = ref.read(coreProvider);
    _camera = ref.read(snapperProvider);
    _tools = ref.read(pageToolsProvider);
    _tab = _Tab.values.asNameMap()[ref.keptNow('scan.tab', 'page')] ?? _Tab.page;
    if (_onAir) _tab = _Tab.desk;
    final placed = ref.keptNow<List<Object?>>('scan.corners', const []);
    if (placed.length == 8) _placed = [for (final v in placed) (v! as num).toDouble()];
    WidgetsBinding.instance.addObserver(this);
    WakelockPlus.enable().ignore();
    if (_tab != _Tab.code) unawaited(_start());
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    WakelockPlus.disable().ignore();
    _next?.cancel();
    super.dispose();
  }

  /// The desk is a webcam right now.
  bool get _onAir => const {
    RoleRun.on,
    RoleRun.starting,
    RoleRun.paused,
  }.contains(_core.now.roles[_core.now.me.id]?[RoleId.scan]?.run);

  bool get _follow => ref.keptNow('scan.follow', true);

  Future<void> _start() async {
    _next?.cancel();
    setState(() {
      _open = false;
      _problem = null;
    });
    try {
      await _tools.forget();
      await _camera.open();
      if (!mounted) return;
      if (_tab == _Tab.code) return unawaited(_camera.close());
      if (_torch) unawaited(_camera.torch(true));
      setState(() => _open = true);
      unawaited(_look());
    } on AppFailure catch (f) {
      if (mounted) setState(() => _problem = f.message);
    }
  }

  /// Looks for the page a few times a second.
  Future<void> _look() async {
    if (!mounted || !_open || _away) return;
    final g = await _camera.grey();
    final c = g == null ? null : await _tools.look(g);
    if (!mounted || !_open) return;
    if (!listEquals(c, _corners)) setState(() => _corners = c);
    if (_tab == _Tab.desk) _aim(c);
    if (g != null &&
        _tab == _Tab.page &&
        !_busy &&
        ref.keptNow('scan.many', true) &&
        _steady.look(c, g.px)) {
      await _add();
    }
    if (mounted) _next = Timer(const Duration(milliseconds: 130), () => unawaited(_look()));
  }

  /// The computer straightens what lies between these corners.
  void _aim(List<double>? c) {
    if (!_onAir || !_follow || c == null) return;
    final old = [
      if (ref.roleNow(RoleId.scan)['desk'] case final List<Object?> l)
        for (final v in l)
          if (v is num) v.toDouble(),
    ];
    if (old.length == 8 &&
        [for (var i = 0; i < 8; i++) (c[i] - old[i]).abs()].every((d) => d < .015)) {
      return;
    }
    ref.setRole(RoleId.scan, {'desk': c});
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state == AppLifecycleState.paused) {
      _away = true;
      _next?.cancel();
      if (!_onAir) unawaited(_camera.close());
    } else if (state == AppLifecycleState.resumed && _away) {
      _away = false;
      if (_tab != _Tab.code) unawaited(_start());
    }
  }

  Future<void> _go(_Tab t) async {
    if (t == _tab) return;
    final was = _tab;
    setState(() {
      _tab = t;
      _done = _savedAt = _text = _problem = null;
      _code = null;
    });
    ref.keep('scan.tab', t.name);
    if (was == _Tab.desk && _onAir) {
      // The other pages want sharper pictures than a call gets.
      ref.stopRole(RoleId.scan);
      await _camera.close();
    }
    if (t == _Tab.code) {
      _next?.cancel();
      setState(() => _open = false);
      await _camera.close();
    } else if (!_open || (was == _Tab.desk)) {
      await _start();
    }
  }

  void _light() {
    setState(() => _torch = !_torch);
    if (_tab != _Tab.code) unawaited(_camera.torch(_torch));
  }

  Future<void> _work(Future<void> Function() what) async {
    if (_busy) return;
    setState(() {
      _busy = true;
      _problem = _done = _savedAt = _text = null;
    });
    try {
      await what();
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

  Future<ScanPage> _take() async {
    final at = _corners;
    final photo = await _camera.shoot();
    unawaited(HapticFeedback.mediumImpact());
    return _tools.make(photo, at ?? const [], white: true);
  }

  /// One more page.
  Future<void> _add() => _work(() async {
    final page = await _take();
    _steady.taken();
    if (mounted) ref.read(scannedProvider.notifier).add(page);
  });

  Future<void> _type(String text) => _core.ask('clip.text', {'text': text, 'paste': true});

  Future<void> _sendPages() => _work(() async {
    var pages = ref.read(scannedProvider);
    if (pages.isEmpty) {
      pages = [await _take()];
      _steady.taken();
      ref.read(scannedProvider.notifier).add(pages.first);
    }
    final id = await sendFile(
      _core,
      await _tools.pdf(pages),
      onDone: (d) => mounted ? setState(() => _sent = d) : null,
    );
    final got = await _core.ask('scan.save', {'file': id});
    var typed = false;
    if (ref.keptNow('scan.type', false)) {
      final words = [for (final p in pages) await _tools.read(p.jpg)].join('\n\n').trim();
      if (words.isNotEmpty) {
        await _type(words);
        typed = true;
      }
    }
    if (!mounted) return;
    ref.read(scannedProvider.notifier).clear();
    setState(() {
      _savedAt = got.str('path');
      _done =
          'Saved in Documents/${got.str('folder')} on ${ref.pcName}'
          '${typed ? ', and typed at the cursor' : ''}.';
    });
  });

  Future<void> _sendText() => _work(() async {
    final words = await _tools.read((await _take()).jpg);
    if (words.isEmpty) {
      throw const AppFailure(
        FailureCode.notFound,
        'No text found. Go closer, or turn the light on.',
      );
    }
    final type = ref.keptNow('scan.type', false);
    await _core.ask('clip.text', {'text': words, 'paste': type});
    if (!mounted) return;
    setState(() {
      _text = words;
      _done = type
          ? 'Typed at the cursor of ${ref.pcName}.'
          : 'Copied. Paste it anywhere on ${ref.pcName}.';
    });
  });

  void _onCode(String raw) {
    final c = CodeMeaning.of(raw);
    unawaited(HapticFeedback.mediumImpact());
    setState(() {
      _code = c;
      _done = _problem = null;
    });
    if (ref.keptNow('scan.auto', false)) _typeCode(c);
  }

  void _typeCode(CodeMeaning c) {
    if (ref.read(reachableProvider) == null) {
      setState(() => _problem = 'Your computer is not connected.');
      return;
    }
    _core.input(TextInput(c.typed));
    if (ref.keptNow('scan.enter', false)) _core.press(0x28);
    setState(() => _done = 'Typed on ${ref.pcName}.');
  }

  Future<void> _toggleDesk() => _work(() async {
    final on = _onAir;
    await _camera.close();
    if (mounted) setState(() => _open = false);
    if (on) {
      await _core.run(StopRole(_core.now.me.id, RoleId.scan));
    } else {
      final at = _follow ? _corners : _placed;
      await _core.run(
        StartRole(_core.now.me.id, RoleId.scan, {
          ...ref.roleNow(RoleId.scan),
          'lens': 'back',
          'desk': at,
        }),
      );
    }
    if (mounted) await _start();
  });

  static const _whole = <double>[.08, .08, .92, .08, .92, .92, .08, .92];

  Widget _picture(BuildContext context) {
    final p = context.yf;
    if (_tab == _Tab.code) {
      return ref.watch(qrViewProvider)(onCode: _onCode, torch: _torch);
    }
    if (_problem case final String why when !_open) {
      return Center(
        child: Padding(
          padding: const EdgeInsets.all(YfSpace.l),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            spacing: YfSpace.m,
            children: [
              Text(
                why,
                textAlign: TextAlign.center,
                style: YfType.body.copyWith(color: p.inkSoft),
              ),
              YfQuietButton(label: 'Try again', expand: false, onPage: true, onTap: _start),
            ],
          ),
        ),
      );
    }
    if (!_open) return const Center(child: CircularProgressIndicator());
    final byHand = _tab == _Tab.desk && !ref.kept('scan.follow', true);
    final corners = byHand ? _placed ?? _corners ?? _whole : _corners;
    final pages = ref.watch(scannedProvider);
    return Stack(
      fit: StackFit.expand,
      children: [
        _camera.view(),
        if (corners != null)
          ValueListenableBuilder(
            valueListenable: _camera.size,
            builder: (context, size, _) => PageOutline(
              corners: corners,
              picture: size,
              onMoved: byHand
                  ? (c, {required done}) {
                      setState(() => _placed = c);
                      if (!done) return;
                      ref.keep('scan.corners', c);
                      if (_onAir) ref.setRole(RoleId.scan, {'desk': c});
                    }
                  : null,
            ),
          ),
        if (_tab == _Tab.page) ...[
          if (pages.isNotEmpty)
            Positioned(
              left: 14,
              bottom: 14,
              child: Semantics(
                button: true,
                label: pages.length == 1 ? 'One page scanned' : '${pages.length} pages scanned',
                child: GestureDetector(
                  onTap: () => unawaited(showPages(context)),
                  child: Container(
                    width: 48,
                    height: 64,
                    clipBehavior: Clip.antiAlias,
                    decoration: BoxDecoration(
                      borderRadius: BorderRadius.circular(YfRadii.pill),
                      border: Border.all(color: p.accent, width: 2),
                    ),
                    child: Image.memory(
                      pages.last.jpg,
                      cacheWidth: 144,
                      fit: BoxFit.cover,
                      gaplessPlayback: true,
                    ),
                  ),
                ),
              ),
            ),
          Positioned(
            right: 14,
            bottom: 14,
            child: PictureButton(
              icon: Ph.camera,
              label: 'Take this page',
              onTap: _busy ? null : () => unawaited(_add()),
            ),
          ),
        ],
      ],
    );
  }

  String _hint(bool many) {
    final writes = defaultTargetPlatform == TargetPlatform.iOS
        ? 'printed or handwritten'
        : 'printed';
    return switch (_tab) {
      _Tab.desk when _onAir => 'On air. Choose “yfph Camera” in your call.',
      _Tab.desk => 'Your desk, straightened, as a webcam in any call.',
      _Tab.page when _corners == null => 'Point at a page until its edges show.',
      _Tab.page when many && ref.watch(scannedProvider).isEmpty =>
        'Edges found. Hold still and it is taken by itself.',
      _Tab.page => 'Edges found. Flattened and cleaned before it reaches your PC.',
      _Tab.text => 'Copies $writes text straight to your PC.',
      _Tab.code => 'QR and barcodes are typed wherever your PC’s cursor is.',
    };
  }

  @override
  Widget build(BuildContext context) {
    ref
      ..watch(snapperProvider)
      ..listen(reachableProvider, (_, _) => setState(() {}));
    return Theme(
      data: yfTheme(YfBrand.yfph.dark),
      child: Builder(builder: _page),
    );
  }

  Widget _page(BuildContext context) {
    final p = context.yf;
    final pc = ref.watch(reachableProvider);
    final name = ref.pcName;
    final many = ref.kept('scan.many', true);
    final pages = ref.watch(scannedProvider).length;
    final air = ref.myRole(RoleId.scan);
    final onAir = _onAir;
    YfSwitchRow toggle(IconData icon, String title, String key, bool or, [String? detail]) =>
        YfSwitchRow(
          icon: icon,
          title: title,
          detail: detail,
          value: ref.kept(key, or),
          onChanged: (v) => ref.keep(key, v),
        );
    final typeRow = toggle(Ph.cursorText, 'Type it at the cursor', 'scan.type', false);
    final ready = _open && pc != null && !_busy;
    final button = switch (_tab) {
      _Tab.desk => YfPrimaryButton(
        icon: onAir ? Ph.stop : Ph.videoCamera,
        label: onAir ? 'Stop the desk camera' : 'Use on $name',
        busy: _busy,
        onTap: onAir || ready ? _toggleDesk : null,
      ),
      _Tab.page => YfPrimaryButton(
        icon: Ph.paperPlaneTilt,
        label: 'Send to $name',
        trailing: _sent != null
            ? '${(_sent! * 100).round()}%'
            : pages == 0
            ? null
            : '$pages ${pages == 1 ? 'page' : 'pages'}',
        busy: _busy,
        onTap: pc != null && (pages > 0 || _open) ? _sendPages : null,
      ),
      _Tab.text => YfPrimaryButton(
        icon: Ph.paperPlaneTilt,
        label: 'Send to $name',
        busy: _busy,
        onTap: ready ? _sendText : null,
      ),
      _Tab.code => YfPrimaryButton(
        icon: Ph.cursorText,
        label: '${_code?.verb ?? 'Type it'} on $name',
        onTap: pc != null && _code != null ? () => _typeCode(_code!) : null,
      ),
    };
    final said =
        _problem ??
        (air.run == RoleRun.failed && _tab == _Tab.desk ? air.problem?.message : null) ??
        (pc == null ? 'Your computer is not connected.' : null);
    return YfPage(
      title: 'Document camera',
      actions: [
        ValueListenableBuilder(
          valueListenable: _camera.hasTorch,
          builder: (context, has, _) => has || _tab == _Tab.code
              ? YfIconButton(
                  icon: Ph.flashlight,
                  label: _torch ? 'Light off' : 'Light on',
                  iconColor: _torch ? p.accent : null,
                  onTap: _light,
                )
              : const SizedBox.shrink(),
        ),
      ],
      bottom: button,
      children: [
        YfSegmented(
          values: _Tab.values,
          labels: const ['Live desk', 'Page', 'Text', 'Code'],
          value: _tab,
          onChanged: (t) => unawaited(_go(t)),
        ),
        ClipRRect(
          borderRadius: BorderRadius.circular(YfRadii.picture),
          child: SizedBox(
            height: clampDouble(MediaQuery.sizeOf(context).height * .47, 240, 520),
            child: ColoredBox(color: p.surface, child: _picture(context)),
          ),
        ),
        Semantics(
          liveRegion: true,
          child: Text(
            said ?? _done ?? (_code == null ? _hint(many) : 'Found: ${_code!.title}'),
            style: YfType.body.copyWith(color: said == null ? p.inkSoft : p.warn),
          ),
        ),
        if (_savedAt case final String path)
          YfQuietButton(
            label: 'Open it on $name',
            icon: Ph.filePdf,
            onPage: true,
            onTap: () => unawaited(tryIt(context, () => _core.ask('scan.open', {'path': path}))),
          ),
        if (_text case final String words)
          YfCard(
            child: SelectableText(words, style: YfType.body.copyWith(color: p.ink)),
          ),
        if (_code?.link case final String url when _tab == _Tab.code)
          YfQuietButton(
            label: 'Open it on $name',
            icon: Ph.globe,
            onPage: true,
            onTap: pc == null
                ? null
                : () => unawaited(tryIt(context, () => _core.ask('scan.link', {'url': url}))),
          ),
        YfCard.rows([
          ...switch (_tab) {
            _Tab.desk => [
              toggle(
                Ph.frameCorners,
                'Follow the page',
                'scan.follow',
                true,
                'Off: drag the corners yourself',
              ),
              YfSwitchRow(
                icon: Ph.flipHorizontal,
                title: 'Mirror',
                value: ref.roleSettings(RoleId.scan)['mirror'] == true,
                onChanged: (v) => ref.setRole(RoleId.scan, {'mirror': v}),
              ),
            ],
            _Tab.page => [
              toggle(
                Ph.listNumbers,
                'Keep scanning',
                'scan.many',
                true,
                'Many pages become one PDF',
              ),
              typeRow,
            ],
            _Tab.text => [typeRow],
            _Tab.code => [
              toggle(
                Ph.cursorText,
                'Type every code by itself',
                'scan.auto',
                false,
                'One after the other, as in a shop',
              ),
              if (ref.kept('scan.auto', false))
                toggle(Ph.arrowElbowDownLeft, 'Press Enter after it', 'scan.enter', false),
            ],
          },
        ]),
      ],
    );
  }
}
