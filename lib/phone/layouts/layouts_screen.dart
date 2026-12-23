import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:qr_flutter/qr_flutter.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/pad/layout.dart';
import 'package:yfph/ui/parts.dart';

class _LayoutCardMeta {
  const _LayoutCardMeta(this.id, this.title, this.detail, this.icon, this.route);
  final String id;
  final String title;
  final String detail;
  final IconData icon;
  final String route;
}

const _layoutChoices = <_LayoutCardMeta>[
  _LayoutCardMeta('gamepad', 'Gamepad', 'Two sticks, full buttons', Ph.gameController, '/gamepad'),
  _LayoutCardMeta('wheel', 'Wheel', 'Tilt, pedals, gears', Ph.steeringWheel, '/wheel'),
  _LayoutCardMeta('flight', 'Flight stick', 'Throttle, yaw, flaps', Ph.airplane, '/gamepad'),
  _LayoutCardMeta('arcade', 'Arcade stick', 'Eight big buttons', Ph.joystick, '/gamepad'),
  _LayoutCardMeta('dance', 'Dance pad', 'Phone on the floor', Ph.sneakerMove, '/gamepad'),
  _LayoutCardMeta('one_hand', 'One hand', 'Everything on one side', Ph.sword, '/gamepad'),
  _LayoutCardMeta('screens', 'Second screen', 'Map, inventory, stats', Ph.mapTrifold, '/screens'),
  _LayoutCardMeta('stream', 'Stream the game', 'Play PC games on here', Ph.monitorPlay, '/stream'),
];

/// Game layouts chooser, Feel sliders, grid editor & QR share screen (`Layouts.png`, always dark, G2).
class LayoutsScreen extends ConsumerStatefulWidget {
  const LayoutsScreen({super.key});

  @override
  ConsumerState<LayoutsScreen> createState() => _LayoutsScreenState();
}

class _LayoutsScreenState extends ConsumerState<LayoutsScreen> {
  String _selected = 'gamepad';
  bool _aimByTilt = true;
  double _tiltSpeed = 55;
  bool _vibration = true;
  double _stickSize = 60;

  void _shareQr() {
    final layout = PadLayout(
      id: _selected,
      name: _layoutChoices.where((l) => l.id == _selected).first.title,
      parts: const [
        PadPart(kind: 'stick', at: Rect.fromLTWH(0.05, 0.45, 0.22, 0.44)),
        PadPart(kind: 'face', at: Rect.fromLTWH(0.75, 0.45, 0.22, 0.44)),
      ],
    );
    final payload = layout.toQrPayload();
    showModalBottomSheet<void>(
      context: context,
      builder: (ctx) {
        final p = ctx.yf;
        return Padding(
          padding: const EdgeInsets.all(YfSpace.xl),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            spacing: YfSpace.m,
            children: [
              Text('Share ${layout.name}', style: YfType.heading.copyWith(color: p.ink)),
              Container(
                padding: const EdgeInsets.all(YfSpace.m),
                decoration: BoxDecoration(
                  color: YfBrand.yfph.light.surface,
                  borderRadius: BorderRadius.circular(YfRadii.card),
                ),
                child: QrImageView(
                  data: payload,
                  size: 180,
                  eyeStyle: QrEyeStyle(color: YfBrand.yfph.light.ink),
                  dataModuleStyle: QrDataModuleStyle(color: YfBrand.yfph.light.ink),
                ),
              ),
              Text(
                'Friends scan this code inside yfph to import your layout.',
                textAlign: TextAlign.center,
                style: YfType.caption.copyWith(color: p.inkSoft),
              ),
            ],
          ),
        );
      },
    );
  }

  void _openEditor() {
    ScaffoldMessenger.of(context)
      ..hideCurrentSnackBar()
      ..showSnackBar(
        const SnackBar(content: Text('Drag buttons on the 8 px grid (minimum 44 px).')),
      );
  }

  @override
  Widget build(BuildContext context) {
    return Theme(
      data: yfTheme(YfBrand.yfph.dark),
      child: Builder(
        builder: (context) {
          final p = context.yf;
          return YfPage(
            title: 'Game layouts',
            actions: [
              YfIconButton(icon: Ph.plus, label: 'New layout', filled: true, onTap: _openEditor),
            ],
            children: [
              GridView.builder(
                gridDelegate: const SliverGridDelegateWithFixedCrossAxisCount(
                  crossAxisCount: 2,
                  mainAxisSpacing: YfSpace.cards,
                  crossAxisSpacing: YfSpace.cards,
                  mainAxisExtent: 156,
                ),
                itemCount: _layoutChoices.length,
                shrinkWrap: true,
                physics: const NeverScrollableScrollPhysics(),
                itemBuilder: (context, index) {
                  final item = _layoutChoices[index];
                  return YfCard(
                    onTap: () {
                      setState(() => _selected = item.id);
                      context.push(item.route);
                    },
                    child: MediaQuery.withClampedTextScaling(
                      maxScaleFactor: 1.15,
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        spacing: YfSpace.xs,
                        children: [
                          YfBadge(item.icon, filled: _selected == item.id),
                          const Spacer(),
                          Text(
                            item.title,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: YfType.strong.copyWith(color: p.ink),
                          ),
                          Text(
                            item.detail,
                            maxLines: 2,
                            overflow: TextOverflow.ellipsis,
                            style: YfType.caption.copyWith(color: p.inkSoft),
                          ),
                        ],
                      ),
                    ),
                  );
                },
              ),

              const YfSection('Feel'),
              YfCard.rows([
                YfSwitchRow(
                  icon: Ph.deviceRotate,
                  title: 'Aim by tilting',
                  value: _aimByTilt,
                  onChanged: (v) => setState(() => _aimByTilt = v),
                ),
                YfSliderRow(
                  label: 'Tilt speed',
                  value: _tiltSpeed,
                  onChanged: (v) => setState(() => _tiltSpeed = v),
                ),
                YfSwitchRow(
                  icon: Ph.vibrate,
                  title: 'Vibration',
                  value: _vibration,
                  onChanged: (v) => setState(() => _vibration = v),
                ),
                YfSliderRow(
                  label: 'Stick size',
                  value: _stickSize,
                  onChanged: (v) => setState(() => _stickSize = v),
                ),
              ]),

              YfCard.rows([
                YfRow(
                  icon: Ph.magicWand,
                  title: 'Move and resize buttons',
                  detail: 'Drag them where your thumbs land',
                  trailing: InlineButton(label: 'Edit', onTap: _openEditor),
                ),
                YfRow(
                  icon: Ph.shareNetwork,
                  title: 'Share this layout',
                  detail: 'Friends scan a code',
                  onTap: _shareQr,
                ),
              ]),
            ],
          );
        },
      ),
    );
  }
}
