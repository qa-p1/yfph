import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/ui/deck_tile.dart';

/// The buttons of a page in rows. While [moving] is given they can be dragged: between two others
/// to move, onto another one for a folder.
class DeckBoard extends StatelessWidget {
  const DeckBoard({
    super.key,
    required this.buttons,
    required this.onTap,
    this.columns = 4,
    this.height = 100,
    this.gap = YfSpace.s,
    this.on = const {},
    this.corner = const {},
    this.selected,
    this.onLongPress,
    this.onAdd,
    this.onSlide,
    this.moving,
    this.quickDrag = false,
    this.onDrop,
  });

  final List<DeckButton> buttons;
  final int columns;
  final double height;
  final double gap;

  /// Buttons that show their second face, and what stands in the corner of each.
  final Set<String> on;
  final Map<String, String> corner;
  final String? selected;
  final ValueChanged<DeckButton> onTap;
  final ValueChanged<DeckButton>? onLongPress;
  final VoidCallback? onAdd;

  /// A finger slid up on the volume button.
  final void Function(DeckButton b, double by)? onSlide;
  final DeckMoves? moving;

  /// Dragging starts at once, for a mouse. Fingers press first.
  final bool quickDrag;

  /// Something else was dropped on a button, like a kind of step.
  final void Function(DeckButton b, String what)? onDrop;

  @override
  Widget build(BuildContext context) {
    final count = buttons.length + (onAdd == null ? 0 : 1);
    return LayoutBuilder(
      builder: (context, box) {
        final w = (box.maxWidth - gap * (columns - 1)) / columns;
        return Wrap(
          spacing: gap,
          runSpacing: gap,
          children: [
            for (var i = 0; i < count; i++)
              SizedBox(
                width: w,
                height: height,
                child: i == buttons.length ? AddTile(onTap: onAdd!) : _cell(i, Size(w, height)),
              ),
          ],
        );
      },
    );
  }

  Widget _cell(int i, Size size) {
    final b = buttons[i];
    final tile = DeckTile(
      button: b,
      on: on.contains(b.id),
      corner: corner[b.id] ?? '',
      selected: selected == b.id,
      label: moving == null ? null : 'Change ${b.label}',
      onTap: () => onTap(b),
      onLongPress: onLongPress == null || (moving != null && !quickDrag)
          ? null
          : () => onLongPress!(b),
      onSlide: !b.slider || onSlide == null || moving != null ? null : (by) => onSlide!(b, by),
    );
    if (moving == null) return tile;
    return _Movable(board: this, index: i, size: size, tile: tile);
  }
}

class DeckMoves {
  const DeckMoves({required this.to, this.into});

  /// Put it before the button at this place.
  final void Function(String id, int to) to;

  /// Put it in a folder with this one. Null inside of folders.
  final void Function(String id, String target)? into;
}

class _Movable extends StatefulWidget {
  const _Movable({
    required this.board,
    required this.index,
    required this.size,
    required this.tile,
  });

  final DeckBoard board;
  final int index;
  final Size size;
  final Widget tile;

  @override
  State<_Movable> createState() => _MovableState();
}

enum _Side { before, on, after }

class _MovableState extends State<_Movable> {
  _Side? _side;

  _Side _where(DragTargetDetails<Object> d, bool folders) {
    final box = context.findRenderObject()! as RenderBox;
    // The middle of the tile under the finger.
    final x = box.globalToLocal(d.offset).dx + widget.size.width / 2;
    final part = x / widget.size.width;
    if (folders && part > .28 && part < .72) return _Side.on;
    return part < .5 ? _Side.before : _Side.after;
  }

  @override
  Widget build(BuildContext context) {
    final p = YfBrand.yfph.dark;
    final board = widget.board;
    final b = board.buttons[widget.index];
    final moves = board.moving!;
    bool folders(Object data) =>
        moves.into != null && data is DeckButton && data.folder == null && data.id != b.id;
    final feedback = Material(
      type: MaterialType.transparency,
      child: SizedBox.fromSize(
        size: widget.size,
        child: DeckTile(button: b),
      ),
    );
    final faded = Opacity(opacity: .35, child: widget.tile);
    return DragTarget<Object>(
      onWillAcceptWithDetails: (d) =>
          d.data is DeckButton ? (d.data as DeckButton).id != b.id : board.onDrop != null,
      onMove: (d) {
        final s = d.data is DeckButton ? _where(d, folders(d.data)) : _Side.on;
        if (s != _side) setState(() => _side = s);
      },
      onLeave: (_) => setState(() => _side = null),
      onAcceptWithDetails: (d) {
        setState(() => _side = null);
        final data = d.data;
        if (data is! DeckButton) {
          board.onDrop?.call(b, '$data');
          return;
        }
        switch (_where(d, folders(data))) {
          case _Side.on:
            moves.into!(data.id, b.id);
          case _Side.before:
            moves.to(data.id, widget.index);
          case _Side.after:
            moves.to(data.id, widget.index + 1);
        }
      },
      builder: (context, over, _) {
        final side = over.isEmpty ? null : _side;
        final child = DecoratedBox(
          position: DecorationPosition.foreground,
          decoration: BoxDecoration(
            borderRadius: side == _Side.on ? BorderRadius.circular(YfRadii.card) : null,
            border: switch (side) {
              null => null,
              _Side.on => Border.all(color: p.accent, width: 3),
              _Side.before => Border(left: BorderSide(color: p.accent, width: 4)),
              _Side.after => Border(right: BorderSide(color: p.accent, width: 4)),
            },
          ),
          child: widget.tile,
        );
        return board.quickDrag
            ? Draggable<Object>(data: b, feedback: feedback, childWhenDragging: faded, child: child)
            : LongPressDraggable<Object>(
                data: b,
                feedback: feedback,
                childWhenDragging: faded,
                child: child,
              );
      },
    );
  }
}
