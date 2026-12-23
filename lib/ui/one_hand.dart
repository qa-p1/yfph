import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';

/// Makes the whole app smaller and moves it to the lower corner at the thumb. Every page lays
/// itself out for the room it gets, so it works on all of them.
class OneHand extends StatelessWidget {
  const OneHand({super.key, required this.side, required this.onSide, required this.child});

  /// `left`, `right`, or empty for the whole screen.
  final String side;
  final ValueChanged<String> onSide;
  final Widget child;

  /// Pages need this much.
  static const _least = 320.0;

  @override
  Widget build(BuildContext context) {
    final m = MediaQuery.of(context);
    // Lying phones are held with two hands, and an open keyboard needs the room.
    final fits = side.isNotEmpty && m.size.height > m.size.width && m.size.height >= 600;
    final top = fits && m.viewInsets.bottom == 0 ? m.size.height * .3 : 0.0;
    final width = fits && m.size.width * .86 >= _least ? m.size.width * .86 : m.size.width;
    if (!fits) return child;
    final p = context.yf;
    final left = side == 'left';
    return ColoredBox(
      color: p.line,
      child: Stack(
        children: [
          if (top > 0)
            Positioned(
              top: m.padding.top,
              left: YfSpace.m,
              right: YfSpace.m,
              height: top - m.padding.top,
              child: Row(
                mainAxisAlignment: left ? MainAxisAlignment.start : MainAxisAlignment.end,
                crossAxisAlignment: CrossAxisAlignment.end,
                spacing: YfSpace.s,
                children: [
                  for (final b in [
                    YfIconButton(
                      icon: left ? Ph.arrowRight : Ph.arrowLeft,
                      label: left ? 'Move to the right hand' : 'Move to the left hand',
                      filled: true,
                      onTap: () => onSide(left ? 'right' : 'left'),
                    ),
                    YfIconButton(
                      icon: Ph.arrowsOut,
                      label: 'Whole screen',
                      filled: true,
                      onTap: () => onSide(''),
                    ),
                  ])
                    Padding(
                      padding: const EdgeInsets.only(bottom: YfSpace.s),
                      child: b,
                    ),
                ],
              ),
            ),
          Positioned(
            top: top,
            bottom: 0,
            left: left ? 0 : null,
            right: left ? null : 0,
            width: width,
            child: ClipRRect(
              borderRadius: BorderRadius.vertical(
                top: Radius.circular(top > 0 ? YfRadii.sheet : 0),
              ),
              child: MediaQuery(
                data: m.copyWith(
                  size: Size(width, m.size.height - top),
                  padding: top > 0 ? m.padding.copyWith(top: 0) : m.padding,
                  viewPadding: top > 0 ? m.viewPadding.copyWith(top: 0) : m.viewPadding,
                ),
                child: child,
              ),
            ),
          ),
        ],
      ),
    );
  }
}
