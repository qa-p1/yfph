import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/board.dart';
import 'package:yfph/ui/board_view.dart';

/// The whiteboard that a phone or tablet shows on this computer.
final pcBoardProvider = Provider<Board>((ref) {
  final b = Board();
  ref.onDispose(b.dispose);
  return b;
});

/// That whiteboard over the whole window.
class PcBoardScreen extends ConsumerWidget {
  const PcBoardScreen({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) => Scaffold(
    backgroundColor: boardPaper,
    body: Stack(
      children: [
        Positioned.fill(
          child: Center(child: BoardView(board: ref.watch(pcBoardProvider))),
        ),
        Positioned(
          top: YfSpace.m,
          right: YfSpace.m,
          child: YfIconButton(
            icon: Ph.x,
            label: 'Close the whiteboard',
            color: YfBrand.yfph.light.raised,
            iconColor: YfBrand.yfph.light.ink,
            onTap: () => context.canPop() ? context.pop() : context.go('/desk/home'),
          ),
        ),
      ],
    ),
  );
}
