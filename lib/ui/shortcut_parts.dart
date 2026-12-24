import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/shortcuts.dart';

final shortcutBookProvider = FutureProvider<ShortcutBook>((_) => ShortcutBook.load(rootBundle));

const Map<String, (String, IconData)> _looks = {
  'address': ('Address', Ph.globe),
  'all': ('Select all', Ph.selectionAll),
  'back': ('Back', Ph.arrowLeft),
  'bigger': ('Bigger', Ph.plusCircle),
  'black': ('Black', Ph.moon),
  'blur': ('Blur', Ph.drop),
  'brush': ('Brush', Ph.paintBrush),
  'build': ('Build', Ph.hammer),
  'captions': ('Captions', Ph.closedCaptioning),
  'chat': ('Chat', Ph.chatCircle),
  'close_tab': ('Close', Ph.x),
  'comment': ('Comment', Ph.code),
  'copy': ('Copy', Ph.copy),
  'cut': ('Cut', Ph.scissors),
  'cut_text': ('Cut', Ph.scissors),
  'end': ('End', Ph.stop),
  'eraser': ('Eraser', Ph.eraser),
  'export': ('Export', Ph.export),
  'eyedropper': ('Colour', Ph.eyedropper),
  'find': ('Find', Ph.magnifyingGlass),
  'format': ('Format', Ph.magicWand),
  'forward': ('Forward', Ph.arrowRight),
  'gain': ('Gain', Ph.speakerHigh),
  'hand': ('Raise hand', Ph.hand),
  'inbox': ('Inbox', Ph.tray),
  'leave': ('Leave', Ph.phoneDisconnect),
  'mark_in': ('Mark in', Ph.bracketsSquare),
  'mark_out': ('Mark out', Ph.bracketsSquare),
  'mirror': ('Mirror', Ph.flipHorizontal),
  'mute': ('Mute', Ph.microphoneSlash),
  'new_layer': ('Layer', Ph.stack),
  'new_tab': ('New tab', Ph.plus),
  'next': ('Next', Ph.caretRight),
  'palette': ('Palette', Ph.terminal),
  'paste': ('Paste', Ph.clipboard),
  'play_pause': ('Play', Ph.playPause),
  'quick_open': ('Open', Ph.fileMagnifyingGlass),
  'record': ('Record', Ph.record),
  'redo': ('Redo', Ph.arrowUUpRight),
  'reload': ('Reload', Ph.arrowClockwise),
  'reopen_tab': ('Reopen', Ph.arrowUUpLeft),
  'ripple': ('Ripple', Ph.trash),
  'save': ('Save', Ph.floppyDisk),
  'search': ('Search', Ph.magnifyingGlass),
  'select': ('Select', Ph.selection),
  'share': ('Share', Ph.monitorArrowUp),
  'smaller': ('Smaller', Ph.minusCircle),
  'start': ('Start', Ph.play),
  'terminal': ('Terminal', Ph.terminalWindow),
  'threads': ('Threads', Ph.chatsCircle),
  'undo': ('Undo', Ph.arrowUUpLeft),
  'video': ('Camera', Ph.videoCamera),
  'white': ('White', Ph.sun),
  'zoom': ('Zoom', Ph.magnifyingGlassPlus),
  'zoom_in': ('Zoom in', Ph.magnifyingGlassPlus),
  'zoom_out': ('Zoom out', Ph.magnifyingGlassMinus),
};

/// Name and picture of an action. Null for those that only the jog wheel uses.
(String, IconData)? shortcutLook(String action) => _looks[action];

/// Tiles for shortcuts, four in a row.
class ShortcutTiles extends StatelessWidget {
  const ShortcutTiles({super.key, required this.keys, required this.onTap, this.most = 8});

  final Map<String, List<int>> keys;
  final ValueChanged<List<int>> onTap;
  final int most;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final shown = [
      for (final e in keys.entries)
        if (shortcutLook(e.key) case final look?) (look, e.value),
    ].take(most).toList();
    return LayoutBuilder(
      builder: (context, box) {
        final w = (box.maxWidth - YfSpace.s * 3) / 4;
        return Wrap(
          spacing: YfSpace.s,
          runSpacing: YfSpace.s,
          children: [
            for (final ((name, icon), codes) in shown)
              SizedBox(
                width: w,
                child: YfPress(
                  onTap: () => onTap(codes),
                  haptic: true,
                  color: p.surface,
                  label: name,
                  child: ExcludeSemantics(
                    child: Padding(
                      padding: const EdgeInsets.symmetric(
                        vertical: YfSpace.m,
                        horizontal: YfSpace.xs,
                      ),
                      child: Column(
                        spacing: YfSpace.xs,
                        children: [
                          Icon(icon, size: 20, color: p.accentText),
                          FittedBox(
                            fit: BoxFit.scaleDown,
                            child: Text(
                              name,
                              maxLines: 1,
                              style: YfType.caption.copyWith(color: p.ink),
                            ),
                          ),
                        ],
                      ),
                    ),
                  ),
                ),
              ),
          ],
        );
      },
    );
  }
}
