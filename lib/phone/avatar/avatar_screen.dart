import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/ui/parts.dart';

/// Avatar & face/body tracking screen (`Avatar.png`, always dark, V4).
class AvatarScreen extends ConsumerStatefulWidget {
  const AvatarScreen({super.key});

  @override
  ConsumerState<AvatarScreen> createState() => _AvatarScreenState();
}

class _AvatarScreenState extends ConsumerState<AvatarScreen> {
  String _model = 'Fox';
  bool _face = true;
  bool _hands = true;
  bool _body = false;
  int _outputIdx = 2; // 0 = Webcam, 1 = VTuber (VMC), 2 = Both
  static const _outputs = ['Webcam', 'VTuber', 'Both'];

  void _sync() {
    final core = ref.read(coreProvider);
    core.run(
      StartRole(core.now.me.id, RoleId.avatar, {
        'model': _model.toLowerCase(),
        'face': _face,
        'hands': _hands,
        'body': _body,
        'send_as': _outputs[_outputIdx].toLowerCase(),
      }),
    );
  }

  void _notice(String text) {
    ScaffoldMessenger.of(context)
      ..hideCurrentSnackBar()
      ..showSnackBar(SnackBar(content: Text(text)));
  }

  @override
  Widget build(BuildContext context) {
    return Theme(
      data: yfTheme(YfBrand.yfph.dark),
      child: Builder(
        builder: (context) {
          final p = context.yf;
          return YfPage(
            title: 'Avatar',
            actions: const [YfLive('Tracking')],
            children: [
              // Built-in avatar preview stage
              AspectRatio(
                aspectRatio: 1.0,
                child: Container(
                  decoration: BoxDecoration(
                    color: p.accent,
                    borderRadius: BorderRadius.circular(YfRadii.picture),
                  ),
                  child: CustomPaint(
                    painter: _AvatarStagePainter(
                      model: _model,
                      halo: p.accentSoft,
                      ink: p.ink,
                      bg: p.bg,
                      warm: p.warn,
                      light: p.ink,
                    ),
                  ),
                ),
              ),

              // Model selector chips
              YfChips<String>(
                scroll: true,
                value: _model,
                choices: const [
                  YfChoice('Fox', 'Fox'),
                  YfChoice('Robot', 'Robot'),
                  YfChoice('Just me', 'Just me'),
                  YfChoice('Import', 'Import', icon: Ph.plus),
                ],
                onChanged: (m) {
                  if (m == 'Import') {
                    _notice('Choose a .vrm file on your computer');
                    return;
                  }
                  setState(() => _model = m);
                  _sync();
                },
              ),

              // Face / Hands / Whole body tracking toggles
              YfCard.rows([
                YfSwitchRow(
                  icon: Ph.smiley,
                  title: 'Face',
                  detail: 'Eyes, brows, mouth',
                  value: _face,
                  onChanged: (v) {
                    setState(() => _face = v);
                    _sync();
                  },
                ),
                YfSwitchRow(
                  icon: Ph.handWaving,
                  title: 'Hands',
                  detail: 'Ten fingers',
                  value: _hands,
                  onChanged: (v) {
                    setState(() => _hands = v);
                    _sync();
                  },
                ),
                YfSwitchRow(
                  icon: Ph.personArmsSpread,
                  title: 'Whole body',
                  detail: 'Prop the phone 2 m away',
                  value: _body,
                  onChanged: (v) {
                    setState(() => _body = v);
                    _sync();
                  },
                ),
              ]),

              YfCard(
                child: YfRow(
                  icon: Ph.broadcast,
                  title: 'Send as',
                  detail: 'Webcam, or data for VTuber apps',
                  trailing: InlineButton(
                    label: _outputs[_outputIdx],
                    onTap: () {
                      setState(() => _outputIdx = (_outputIdx + 1) % _outputs.length);
                      _sync();
                    },
                  ),
                ),
              ),
            ],
          );
        },
      ),
    );
  }
}

class _AvatarStagePainter extends CustomPainter {
  _AvatarStagePainter({
    required this.model,
    required this.halo,
    required this.ink,
    required this.bg,
    required this.warm,
    required this.light,
  });

  final String model;
  final Color halo;
  final Color ink;
  final Color bg;
  final Color warm;
  final Color light;

  @override
  void paint(Canvas canvas, Size size) {
    final cx = size.width * 0.5;
    final cy = size.height * 0.5;
    final r = size.width * 0.42;

    canvas.drawCircle(Offset(cx, cy), r, Paint()..color = light.withValues(alpha: 0.14));

    // Shoulders
    canvas.drawOval(
      Rect.fromCenter(
        center: Offset(cx, size.height * 0.96),
        width: size.width * 0.56,
        height: size.height * 0.34,
      ),
      Paint()..color = bg,
    );

    if (model == 'Robot') {
      final headRect = RRect.fromRectAndRadius(
        Rect.fromCenter(center: Offset(cx, cy), width: r * 1.1, height: r * 1.0),
        const Radius.circular(YfRadii.card),
      );
      canvas.drawRRect(headRect, Paint()..color = halo);
      canvas.drawCircle(Offset(cx - r * 0.25, cy - 8), 10, Paint()..color = bg);
      canvas.drawCircle(Offset(cx + r * 0.25, cy - 8), 10, Paint()..color = bg);
      canvas.drawRRect(
        RRect.fromRectAndRadius(
          Rect.fromCenter(center: Offset(cx, cy + 28), width: r * 0.5, height: 12),
          const Radius.circular(YfSpace.xs),
        ),
        Paint()..color = bg,
      );
      return;
    }

    // Stylized Fox head matching Avatar.png
    final furPaint = Paint()..color = warm;
    final earLeft = Path()
      ..moveTo(cx - r * 0.58, cy - r * 0.2)
      ..lineTo(cx - r * 0.55, cy - r * 0.85)
      ..lineTo(cx - r * 0.08, cy - r * 0.42)
      ..close();
    final earRight = Path()
      ..moveTo(cx + r * 0.58, cy - r * 0.2)
      ..lineTo(cx + r * 0.55, cy - r * 0.85)
      ..lineTo(cx + r * 0.08, cy - r * 0.42)
      ..close();
    canvas.drawPath(earLeft, furPaint);
    canvas.drawPath(earRight, furPaint);

    canvas.drawOval(
      Rect.fromCenter(center: Offset(cx, cy + 4), width: r * 1.24, height: r * 1.22),
      furPaint,
    );

    // Light cheeks
    final cheek = Path()
      ..moveTo(cx - r * 0.55, cy + r * 0.14)
      ..quadraticBezierTo(cx, cy + r * 0.72, cx + r * 0.55, cy + r * 0.14)
      ..quadraticBezierTo(cx, cy + r * 0.32, cx - r * 0.55, cy + r * 0.14)
      ..close();
    canvas.drawPath(cheek, Paint()..color = light.withValues(alpha: 0.92));

    // Eyes & nose
    canvas.drawCircle(Offset(cx - r * 0.24, cy - r * 0.06), 10, Paint()..color = bg);
    canvas.drawCircle(Offset(cx + r * 0.24, cy - r * 0.06), 10, Paint()..color = bg);
    canvas.drawCircle(Offset(cx - r * 0.26, cy - r * 0.09), 3, Paint()..color = light);
    canvas.drawCircle(Offset(cx + r * 0.22, cy - r * 0.09), 3, Paint()..color = light);
    canvas.drawCircle(Offset(cx, cy + r * 0.20), 7, Paint()..color = bg);
  }

  @override
  bool shouldRepaint(covariant _AvatarStagePainter old) => old.model != model;
}
