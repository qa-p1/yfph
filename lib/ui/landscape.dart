import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wakelock_plus/wakelock_plus.dart';
import 'package:yf_kit/yf_kit.dart';

/// A page held sideways: controllers, streams, a second screen. It turns the phone's screen, hides
/// the system's bars and keeps it awake. Where the system does not turn it, the page turns itself.
class SidewaysPage extends StatefulWidget {
  const SidewaysPage({super.key, required this.child, this.turn = true});

  final Widget child;

  /// Off leaves the turning to the person, for pages that work both ways.
  final bool turn;

  @override
  State<SidewaysPage> createState() => _SidewaysPageState();
}

class _SidewaysPageState extends State<SidewaysPage> {
  @override
  void initState() {
    super.initState();
    if (widget.turn) {
      SystemChrome.setPreferredOrientations(const [
        DeviceOrientation.landscapeLeft,
        DeviceOrientation.landscapeRight,
      ]);
    }
    SystemChrome.setEnabledSystemUIMode(SystemUiMode.immersiveSticky);
    WakelockPlus.enable().ignore();
  }

  @override
  void dispose() {
    if (widget.turn) SystemChrome.setPreferredOrientations(const []);
    SystemChrome.setEnabledSystemUIMode(SystemUiMode.edgeToEdge);
    WakelockPlus.disable().ignore();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => Theme(
    data: yfTheme(YfBrand.yfph.dark),
    child: Builder(
      builder: (context) => Scaffold(
        backgroundColor: context.yf.bg,
        resizeToAvoidBottomInset: false,
        body: LayoutBuilder(
          builder: (context, box) {
            final turned = widget.turn && box.maxHeight > box.maxWidth;
            final inside = SafeArea(minimum: const EdgeInsets.all(YfSpace.xs), child: widget.child);
            return turned ? RotatedBox(quarterTurns: 1, child: inside) : inside;
          },
        ),
      ),
    ),
  );
}
