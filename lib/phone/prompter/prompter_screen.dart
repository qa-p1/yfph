import 'dart:async';
import 'dart:math' as math;

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/prompter.dart';

const _defaultScript =
    'Hi everyone, thanks for joining.\n\n'
    "Today I'll show you how one old phone became my whole desk setup.\n\n"
    "First, the camera. I didn't buy anything new.";

/// Teleprompter screen (`Prompter.png`, always dark, V2).
class PrompterScreen extends ConsumerStatefulWidget {
  const PrompterScreen({super.key});

  @override
  ConsumerState<PrompterScreen> createState() => _PrompterScreenState();
}

class _PrompterScreenState extends ConsumerState<PrompterScreen> {
  final _scrollController = ScrollController();
  late final PrompterScroll _engine;
  StreamSubscription<List<double>>? _levelSub;
  Timer? _tick;
  String _script = _defaultScript;
  double _speedPct = 42;
  double _textSizePct = 55;
  bool _voiceScroll = true;
  bool _mirror = false;
  bool _reading = false;
  Duration _elapsed = Duration.zero;

  @override
  void initState() {
    super.initState();
    _engine = PrompterScroll(linesPerMinute: _lpmFromPct(_speedPct), voiceGated: _voiceScroll);
  }

  double _lpmFromPct(double pct) => 8.0 + (pct / 100.0) * 48.0;

  void _toggleReading() {
    setState(() {
      _reading = !_reading;
      if (_reading) {
        _engine.start();
        _tick?.cancel();
        _levelSub?.cancel();
        final core = ref.read(coreProvider);
        _levelSub = core.levels(RoleId.mic).listen((vals) {
          if (vals.isNotEmpty) {
            _engine.hear(vals.last, at: _elapsed);
          }
        });
        _tick = Timer.periodic(const Duration(milliseconds: 33), (_) {
          if (!mounted) return;
          _elapsed += const Duration(milliseconds: 33);
          final pos = _engine.position(_elapsed);
          if (_scrollController.hasClients) {
            final max = _scrollController.position.maxScrollExtent;
            _scrollController.jumpTo(pos.clamp(0.0, max));
          }
        });
      } else {
        _engine.pause();
        _tick?.cancel();
        _levelSub?.cancel();
      }
    });
  }

  Future<void> _editScript() async {
    final ctrl = TextEditingController(text: _script);
    final updated = await showModalBottomSheet<String>(
      context: context,
      isScrollControlled: true,
      builder: (ctx) {
        final p = ctx.yf;
        return Padding(
          padding: EdgeInsets.fromLTRB(
            YfSpace.l,
            YfSpace.l,
            YfSpace.l,
            MediaQuery.viewInsetsOf(ctx).bottom + YfSpace.l,
          ),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            spacing: YfSpace.m,
            children: [
              Text('Edit script', style: YfType.heading.copyWith(color: p.ink)),
              TextField(
                controller: ctrl,
                maxLines: 6,
                decoration: const InputDecoration(hintText: 'Paste or type your script'),
              ),
              YfPrimaryButton(label: 'Save script', onTap: () => Navigator.of(ctx).pop(ctrl.text)),
            ],
          ),
        );
      },
    );
    ctrl.dispose();
    if (updated != null && updated.trim().isNotEmpty && mounted) {
      setState(() => _script = updated);
    }
  }

  @override
  void dispose() {
    _tick?.cancel();
    _levelSub?.cancel();
    _scrollController.dispose();
    super.dispose();
  }

  String _formatDuration(Duration d) {
    final m = d.inMinutes;
    final s = (d.inSeconds % 60).toString().padLeft(2, '0');
    return '$m:$s';
  }

  @override
  Widget build(BuildContext context) {
    final est = _engine.estimateDuration(_script);
    final scriptStyle = _textSizePct < 33
        ? YfType.heading
        : _textSizePct < 68
        ? YfType.headline
        : YfType.display;
    return Theme(
      data: yfTheme(YfBrand.yfph.dark),
      child: Builder(
        builder: (context) {
          final p = context.yf;
          final paragraphs = _script.split('\n\n');
          return YfPage(
            title: 'Teleprompter',
            actions: [
              YfIconButton(icon: Ph.pencilSimple, label: 'Edit script', onTap: _editScript),
            ],
            children: [
              // Subtle live camera dot right below the front lens
              Center(
                child: Container(
                  width: 10,
                  height: 10,
                  decoration: BoxDecoration(color: p.warn, shape: BoxShape.circle),
                ),
              ),

              // Mirrorable scrolling script area
              SizedBox(
                height: 240,
                child: Transform(
                  alignment: Alignment.center,
                  transform: _mirror ? Matrix4.rotationY(math.pi) : Matrix4.identity(),
                  child: SingleChildScrollView(
                    controller: _scrollController,
                    child: Column(
                      spacing: YfSpace.l,
                      children: [
                        for (var i = 0; i < paragraphs.length; i++)
                          Text(
                            paragraphs[i],
                            textAlign: TextAlign.center,
                            style: scriptStyle.copyWith(color: i == 1 ? p.ink : p.inkSoft),
                          ),
                      ],
                    ),
                  ),
                ),
              ),

              // Controls card
              YfCard.rows([
                YfSliderRow(
                  icon: Ph.gauge,
                  label: 'Speed',
                  labelWidth: 74,
                  value: _speedPct,
                  onChanged: (v) {
                    setState(() {
                      _speedPct = v;
                      _engine.linesPerMinute = _lpmFromPct(v);
                    });
                  },
                ),
                YfSliderRow(
                  icon: Ph.textAa,
                  label: 'Text size',
                  labelWidth: 74,
                  value: _textSizePct,
                  onChanged: (v) => setState(() => _textSizePct = v),
                ),
                YfSwitchRow(
                  icon: Ph.microphone,
                  title: 'Scroll with my voice',
                  value: _voiceScroll,
                  onChanged: (v) {
                    setState(() {
                      _voiceScroll = v;
                      _engine.voiceGated = v;
                    });
                  },
                ),
                YfSwitchRow(
                  icon: Ph.arrowsLeftRight,
                  title: 'Mirror for glass rigs',
                  value: _mirror,
                  onChanged: (v) => setState(() => _mirror = v),
                ),
              ]),

              YfPrimaryButton(
                icon: _reading ? Ph.pause : Ph.play,
                label: _reading ? 'Pause reading' : 'Start reading',
                trailing: _formatDuration(est),
                onTap: _toggleReading,
              ),
            ],
          );
        },
      ),
    );
  }
}
