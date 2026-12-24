import 'dart:async';
import 'dart:convert';

import 'package:flutter/scheduler.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wakelock_plus/wakelock_plus.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/prompter.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/ui/parts.dart';

const _sample =
    'Hi everyone, thanks for joining.\n\n'
    'Today I’ll show you how one old phone became my whole desk setup.\n\n'
    'First, the camera. I didn’t buy anything new.';

/// Your words next to the lens, scrolling as you read (`Prompter.png`, always dark).
class PrompterScreen extends ConsumerStatefulWidget {
  const PrompterScreen({super.key});

  @override
  ConsumerState<PrompterScreen> createState() => _PrompterScreenState();
}

class _PrompterScreenState extends ConsumerState<PrompterScreen>
    with SingleTickerProviderStateMixin {
  final _scroll = ScrollController();
  final _pace = PrompterScroll();
  late final Ticker _ticker = createTicker(_tick);
  StreamSubscription<List<double>>? _levels;
  Duration _before = Duration.zero;
  Duration _read = Duration.zero;

  StreamSubscription<ToldEvent>? _fromPc;

  bool get _reading => _ticker.isActive;

  @override
  void initState() {
    super.initState();
    // The computer can start it, stop it and close this page.
    _fromPc = ref.read(coreProvider).told('prompter').listen((e) {
      if (!mounted) return;
      switch (e.v['do']) {
        case 'toggle':
          _reading ? _pause() : _begin?.call();
        case 'close':
          _pause();
          unawaited(Navigator.of(context).maybePop());
      }
    });
  }

  /// Starts reading with what is set right now.
  VoidCallback? _begin;

  @override
  void dispose() {
    _ticker.dispose();
    unawaited(_levels?.cancel());
    unawaited(_fromPc?.cancel());
    _scroll.dispose();
    WakelockPlus.disable().ignore();
    super.dispose();
  }

  static double _linesPerMinute(double speed) => 8 + speed / 100 * 48;

  void _tick(Duration t) {
    _read += t - _before;
    _before = t;
    if (!_scroll.hasClients) return;
    final end = _scroll.position.maxScrollExtent;
    final at = _pace.position(_read);
    _scroll.jumpTo(at.clamp(0, end));
    if (at >= end) _pause();
  }

  void _start({required double speed, required bool voice, required double line}) {
    if (_scroll.hasClients && _scroll.offset >= _scroll.position.maxScrollExtent) {
      _scroll.jumpTo(0);
    }
    _pace
      ..linesPerMinute = _linesPerMinute(speed)
      ..lineHeightPx = line
      ..voiceGated = voice
      ..jumpTo(_scroll.hasClients ? _scroll.offset : 0)
      ..start();
    _before = Duration.zero;
    if (voice) {
      _levels = ref.read(coreProvider).levels(RoleId.mic).listen((v) {
        if (v.isNotEmpty) _pace.hear(v.last, at: _read);
      });
    }
    WakelockPlus.enable().ignore();
    setState(() => unawaited(_ticker.start()));
  }

  void _pause() {
    _pace.pause();
    _ticker.stop();
    unawaited(_levels?.cancel());
    _levels = null;
    WakelockPlus.disable().ignore();
    if (mounted) setState(() {});
  }

  Future<void> _edit(String now) async {
    final text = await askText(
      context,
      title: 'Your script',
      yes: 'Save',
      start: now,
      hint: 'Type or paste what you want to say',
      max: 40000,
      lines: 8,
      keyboard: TextInputType.multiline,
    );
    if (text != null && mounted) {
      ref.keep('prompter.text', text.trim());
      if (_scroll.hasClients) _scroll.jumpTo(0);
    }
  }

  Future<void> _open() async {
    final f = await pickFile(kinds: const ['txt', 'md', 'text']);
    if (f == null || !mounted) return;
    final text = utf8.decode(f.bytes, allowMalformed: true).trim();
    if (text.isEmpty) {
      say(context, 'That file is empty');
      return;
    }
    ref.keep('prompter.text', text);
    if (_scroll.hasClients) _scroll.jumpTo(0);
  }

  @override
  Widget build(BuildContext context) {
    final kept = ref.kept('prompter.text', '');
    final script = kept.isEmpty ? _sample : kept;
    final speed = ref.kept('prompter.speed', 42.0);
    final size = ref.kept('prompter.size', 34.0);
    final mirror = ref.kept('prompter.mirror', false);
    final micOn = ref.myRole(RoleId.mic).run == RoleRun.on;
    final voice = ref.kept('prompter.voice', true) && micOn;
    final base = YfType.headline;
    final style = base.apply(fontSizeFactor: size / base.fontSize!);
    final line = size * (style.height ?? 1.2);
    _pace.linesPerMinute = _linesPerMinute(speed);
    final whole = _pace.estimateDuration(script);
    final done = _scroll.hasClients && _scroll.position.maxScrollExtent > 0
        ? _scroll.offset / _scroll.position.maxScrollExtent
        : 0.0;
    final left = whole * (1 - done.clamp(0, 1));

    void begin() => _start(speed: speed, voice: voice, line: line);
    _begin = begin;

    return DarkPage(
      builder: (context) {
        final p = context.yf;
        final words = Transform.flip(
          flipX: mirror,
          child: ShaderMask(
            blendMode: BlendMode.dstIn,
            shaderCallback: (r) => LinearGradient(
              begin: Alignment.topCenter,
              end: Alignment.bottomCenter,
              colors: [p.ink, p.ink, p.ink.withValues(alpha: 0.25)],
              stops: const [0, 0.45, 1],
            ).createShader(r),
            child: SingleChildScrollView(
              controller: _scroll,
              physics: _reading ? const NeverScrollableScrollPhysics() : null,
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  Text(
                    script,
                    textAlign: TextAlign.center,
                    style: style.copyWith(color: p.ink),
                    textScaler: TextScaler.noScaling,
                  ),
                  // So that the last line can come up to the lens.
                  SizedBox(height: line * 5),
                ],
              ),
            ),
          ),
        );
        final lens = Center(
          child: Container(
            width: 14,
            height: 14,
            decoration: BoxDecoration(
              color: _reading ? p.warn : p.inkFaint,
              shape: BoxShape.circle,
            ),
          ),
        );
        if (_reading) {
          return Scaffold(
            backgroundColor: p.bg,
            body: Semantics(
              button: true,
              label: 'Pause',
              child: GestureDetector(
                behavior: HitTestBehavior.opaque,
                onTap: _pause,
                child: SafeArea(
                  child: Padding(
                    padding: const EdgeInsets.symmetric(horizontal: YfSpace.xl),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      spacing: YfSpace.m,
                      children: [
                        lens,
                        Expanded(child: words),
                        Padding(
                          padding: const EdgeInsets.only(bottom: YfSpace.m),
                          child: Text(
                            'Tap to pause',
                            textAlign: TextAlign.center,
                            style: YfType.caption.copyWith(color: p.inkFaint),
                          ),
                        ),
                      ],
                    ),
                  ),
                ),
              ),
            ),
          );
        }
        return YfPage(
          title: 'Teleprompter',
          actions: [
            YfIconButton(
              icon: Ph.folderOpen,
              label: 'Open a text file',
              onTap: () => unawaited(_open()),
            ),
            YfIconButton(
              icon: Ph.pencilSimple,
              label: 'Edit script',
              onTap: () => unawaited(_edit(kept)),
            ),
          ],
          children: [
            lens,
            SizedBox(
              height: (MediaQuery.sizeOf(context).height * 0.4).clamp(200, 420),
              child: words,
            ),
            YfCard.rows([
              LiveSlider(
                icon: Ph.gauge,
                label: 'Speed',
                labelWidth: 74,
                value: speed,
                onChanged: (v) => ref.keep('prompter.speed', v),
              ),
              LiveSlider(
                icon: Ph.textAa,
                label: 'Text size',
                labelWidth: 74,
                min: 20,
                max: 64,
                unit: '',
                value: size,
                onMoving: (v) => ref.keep('prompter.size', v),
                onChanged: (v) => ref.keep('prompter.size', v),
              ),
              YfSwitchRow(
                icon: Ph.microphone,
                title: 'Scroll with my voice',
                detail: micOn ? 'Waits when you stop talking' : 'Works while the yfph mic is on',
                value: voice,
                onChanged: micOn ? (v) => ref.keep('prompter.voice', v) : null,
              ),
              YfSwitchRow(
                icon: Ph.arrowsLeftRight,
                title: 'Mirror for glass rigs',
                value: mirror,
                onChanged: (v) => ref.keep('prompter.mirror', v),
              ),
            ]),
            YfPrimaryButton(
              icon: Ph.play,
              label: done > 0.01 && done < 0.99 ? 'Go on reading' : 'Start reading',
              trailing: '${left.inMinutes}:${(left.inSeconds % 60).toString().padLeft(2, '0')}',
              onTap: begin,
            ),
          ],
        );
      },
    );
  }
}
