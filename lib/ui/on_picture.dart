import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';

/// A round button on top of a picture.
class PictureButton extends StatelessWidget {
  const PictureButton({
    super.key,
    required this.icon,
    required this.label,
    required this.onTap,
    this.on = false,
  });

  final IconData icon;
  final String label;
  final VoidCallback? onTap;
  final bool on;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return YfIconButton(
      icon: icon,
      label: label,
      size: 48,
      filled: on,
      color: on ? p.accent : p.surface.withValues(alpha: 0.86),
      iconColor: on ? p.onAccent : p.ink,
      onTap: onTap,
    );
  }
}
