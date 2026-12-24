import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/board.dart';

/// The colour of a pen on a board. The paper is always light, like paper.
Color boardInk(String ink) => switch (ink) {
  'cobalt' => YfBrand.yfph.light.accent,
  'brick' => YfSwatch.brick.color,
  'pine' => YfSwatch.pine.color,
  'sun' => YfSwatch.sun.color,
  // The players of a party have a few more.
  'plum' => YfSwatch.plum.color,
  'apricot' => YfSwatch.apricot.color,
  'mist' => YfSwatch.mist.color,
  _ => YfBrand.yfph.light.ink,
};

Color get boardPaper => YfBrand.yfph.light.surface;

/// The paper with all its lines, as large as fits.
class BoardView extends StatelessWidget {
  const BoardView({super.key, required this.board});

  final Board board;

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: board,
    builder: (context, _) => RepaintBoundary(
      child: AspectRatio(
        aspectRatio: board.ratio,
        child: CustomPaint(painter: _BoardPainter(board), child: const SizedBox.expand()),
      ),
    ),
  );
}

class _BoardPainter extends CustomPainter {
  _BoardPainter(this.board) : super(repaint: board);

  final Board board;

  @override
  void paint(Canvas canvas, Size size) {
    canvas
      ..clipRect(Offset.zero & size)
      ..drawPaint(Paint()..color = boardPaper);
    board.paint(canvas, size.width, boardInk);
  }

  @override
  bool shouldRepaint(_BoardPainter old) => old.board != board;
}
