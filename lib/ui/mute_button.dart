import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';

/// The large mute / push-to-talk control on Mic and Meeting.
/// Colour, icon, and text all change between live and muted so they are
/// unmistakable from two metres away.
class MuteButton extends StatelessWidget {
  const MuteButton({
    super.key,
    required this.muted,
    required this.enabled,
    required this.onTap,
    this.pushToTalk = false,
    this.onHoldStart,
    this.onHoldEnd,
    this.tide = 0.65,
    this.compact = false,
  });

  final bool muted;
  final bool enabled;
  final VoidCallback? onTap;
  final bool pushToTalk;
  final VoidCallback? onHoldStart;
  final VoidCallback? onHoldEnd;
  final double tide;
  final bool compact;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final live = !muted && enabled;
    final bg = live ? p.accent : p.raised;
    final fg = live ? p.onAccent : (enabled ? p.ink : p.inkSoft);
    final title = pushToTalk
        ? (live ? 'Talking' : 'Hold to talk')
        : (live ? "You're live" : 'Muted');
    final subtitle = pushToTalk
        ? (live ? 'Release to mute' : 'Press and hold')
        : (live ? 'Tap to mute' : 'Tap to unmute');
    final icon = live ? Ph.microphone : Ph.microphoneSlash;

    Widget content = ConstrainedBox(
      constraints: BoxConstraints(minHeight: compact ? 88 : 112),
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: YfSpace.xl, vertical: YfSpace.l),
        child: Row(
          spacing: YfSpace.l,
          children: [
            Icon(icon, size: 32, color: fg),
            Expanded(
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.start,
                spacing: YfSpace.xs,
                children: [
                  Text(title, style: YfType.heading.copyWith(color: fg)),
                  Text(subtitle, style: YfType.caption.copyWith(color: live ? fg : p.inkSoft)),
                ],
              ),
            ),
          ],
        ),
      ),
    );

    if (live) {
      content = YfTide(
        fraction: tide.clamp(0.15, 0.95),
        color: p.onAccent.withValues(alpha: 0.14),
        child: content,
      );
    }

    if (pushToTalk && enabled) {
      return Semantics(
        button: true,
        label: '$title. $subtitle',
        child: GestureDetector(
          onTapDown: (_) => onHoldStart?.call(),
          onTapUp: (_) => onHoldEnd?.call(),
          onTapCancel: () => onHoldEnd?.call(),
          child: Material(
            color: bg,
            borderRadius: BorderRadius.circular(YfRadii.card),
            clipBehavior: Clip.antiAlias,
            child: content,
          ),
        ),
      );
    }

    return YfPress(
      onTap: enabled ? onTap : null,
      radius: YfRadii.card,
      color: bg,
      haptic: true,
      selected: live,
      label: '$title. $subtitle',
      child: content,
    );
  }
}
