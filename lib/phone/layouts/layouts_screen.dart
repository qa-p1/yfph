import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:qr_flutter/qr_flutter.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/pad/layout.dart';
import 'package:yfph/phone/gamepad/layouts_store.dart';
import 'package:yfph/ui/parts.dart';
import 'package:yfph/ui/qr_view.dart';

const _about = <String, (String, String, IconData)>{
  'gamepad': ('Gamepad', 'Two sticks, full buttons', Ph.gameController),
  'wheel': ('Wheel', 'Tilt, pedals, gears', Ph.steeringWheel),
  'flight': ('Flight stick', 'Throttle, yaw, flaps', Ph.airplane),
  'arcade': ('Arcade stick', 'Eight big buttons', Ph.joystick),
  'dance': ('Dance pad', 'Phone on the floor', Ph.sneakerMove),
  'one_hand': ('One hand', 'Everything on one side', Ph.sword),
};

/// Every game layout, how it feels, the editor and sharing (`Layouts.png`, always dark).
class LayoutsScreen extends ConsumerWidget {
  const LayoutsScreen({super.key});

  void _play(BuildContext context, WidgetRef ref, String id) {
    ref.keep('pad.layout', id);
    context.push(id == 'wheel' ? '/wheel' : '/gamepad?layout=$id');
  }

  Future<void> _new(BuildContext context, WidgetRef ref, PadLayout from) async {
    final pick = await showYfSheet<String>(
      context,
      builder: (ctx) => Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          Text('New layout', style: YfType.heading.copyWith(color: ctx.yf.ink)),
          YfCard.rows([
            YfRow(
              icon: Ph.copy,
              title: 'Start from ${from.name}',
              detail: 'Then move things around',
              onTap: () => Navigator.of(ctx).pop('copy'),
            ),
            YfRow(
              icon: Ph.qrCode,
              title: "Scan a friend's layout",
              detail: 'From their "Share this layout"',
              onTap: () => Navigator.of(ctx).pop('scan'),
            ),
          ]),
        ],
      ),
    );
    if (!context.mounted || pick == null) return;
    if (pick == 'copy') {
      final id = 'mine-${DateTime.now().millisecondsSinceEpoch.toRadixString(36)}';
      ref.saveLayout(PadLayout(id: id, name: 'My ${from.name.toLowerCase()}', parts: from.parts));
      ref.keep('pad.layout', id);
      await context.push('/layouts/$id');
    } else {
      await _scan(context, ref);
    }
  }

  Future<void> _scan(BuildContext context, WidgetRef ref) async {
    final got = await showYfSheet<PadLayout>(
      context,
      builder: (ctx) => Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          Text('Scan their code', style: YfType.heading.copyWith(color: ctx.yf.ink)),
          ClipRRect(
            borderRadius: BorderRadius.circular(YfRadii.picture),
            child: SizedBox(
              height: 300,
              child: ref.read(qrViewProvider)(
                onCode: (raw) {
                  final (layout, why) = PadLayout.fromQrPayload(raw);
                  if (layout != null) {
                    Navigator.of(ctx).pop(layout);
                  } else {
                    say(context, why!.message);
                  }
                },
              ),
            ),
          ),
          YfQuietButton(label: 'Cancel', onTap: () => Navigator.of(ctx).pop()),
        ],
      ),
    );
    if (got == null || !context.mounted) return;
    final id = 'mine-${DateTime.now().millisecondsSinceEpoch.toRadixString(36)}';
    ref.saveLayout(PadLayout(id: id, name: got.name, parts: got.parts));
    ref.keep('pad.layout', id);
    say(context, 'Added ${got.name}');
  }

  void _share(BuildContext context, PadLayout layout) => showYfSheet<void>(
    context,
    builder: (ctx) => Column(
      mainAxisSize: MainAxisSize.min,
      spacing: YfSpace.m,
      children: [
        Text('Share ${layout.name}', style: YfType.heading.copyWith(color: ctx.yf.ink)),
        Container(
          padding: const EdgeInsets.all(YfSpace.m),
          decoration: BoxDecoration(
            color: YfBrand.yfph.light.surface,
            borderRadius: BorderRadius.circular(YfRadii.card),
          ),
          child: QrImageView(
            data: layout.toQrPayload(),
            size: 240,
            padding: EdgeInsets.zero,
            eyeStyle: QrEyeStyle(eyeShape: QrEyeShape.square, color: YfBrand.yfph.light.ink),
            dataModuleStyle: QrDataModuleStyle(
              dataModuleShape: QrDataModuleShape.square,
              color: YfBrand.yfph.light.ink,
            ),
          ),
        ),
        Text(
          'A friend opens Game layouts in yfph, taps + and scans this.',
          textAlign: TextAlign.center,
          style: YfType.caption.copyWith(color: ctx.yf.inkSoft),
        ),
      ],
    ),
  );

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final layouts = ref.watch(layoutsProvider);
    final chosen = ref.kept('pad.layout', 'gamepad');
    final now = layouts.where((l) => l.id == chosen).firstOrNull ?? layouts.firstOrNull;
    final cards = <(String, String, IconData, bool, VoidCallback)>[
      for (final l in layouts)
        (
          _about[l.id]?.$1 ?? l.name,
          _about[l.id]?.$2 ?? 'Your own, ${l.parts.length} parts',
          _about[l.id]?.$3 ?? Ph.gameController,
          l.id == now?.id,
          () => _play(context, ref, l.id),
        ),
      (
        'Second screen',
        'Map, inventory, stats',
        Ph.mapTrifold,
        false,
        () => context.push('/screens'),
      ),
      (
        'Stream the game',
        'Play PC games on here',
        Ph.monitorPlay,
        false,
        () => context.push('/stream'),
      ),
    ];
    return Theme(
      data: yfTheme(YfBrand.yfph.dark),
      child: Builder(
        builder: (context) {
          final p = context.yf;
          final big = MediaQuery.textScalerOf(context).scale(1);
          return YfPage(
            title: 'Game layouts',
            actions: [
              YfIconButton(
                icon: Ph.plus,
                label: 'New layout',
                filled: true,
                onTap: now == null ? null : () => _new(context, ref, now),
              ),
            ],
            children: [
              GridView.builder(
                gridDelegate: SliverGridDelegateWithMaxCrossAxisExtent(
                  maxCrossAxisExtent: 220 * big.clamp(1.0, 1.3),
                  mainAxisSpacing: YfSpace.cards,
                  crossAxisSpacing: YfSpace.cards,
                  mainAxisExtent: 74 + 62 * big,
                ),
                padding: EdgeInsets.zero,
                itemCount: cards.length,
                shrinkWrap: true,
                physics: const NeverScrollableScrollPhysics(),
                itemBuilder: (context, i) {
                  final (title, detail, icon, on, tap) = cards[i];
                  return Semantics(
                    selected: on,
                    child: YfCard(
                      onTap: tap,
                      padding: const EdgeInsets.all(YfSpace.m),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          YfBadge(icon, filled: on),
                          const SizedBox(height: YfSpace.s),
                          Text(
                            title,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: YfType.strong.copyWith(color: p.ink),
                          ),
                          Flexible(
                            child: Text(
                              detail,
                              maxLines: 2,
                              overflow: TextOverflow.ellipsis,
                              style: YfType.caption.copyWith(color: p.inkSoft),
                            ),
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
                  value: ref.kept('pad.tilt', false),
                  onChanged: (v) => ref.keep('pad.tilt', v),
                ),
                LiveSlider(
                  label: 'Tilt speed',
                  value: ref.kept('pad.tilt_speed', 55.0),
                  onChanged: (v) => ref.keep('pad.tilt_speed', v),
                ),
                YfSwitchRow(
                  icon: Ph.vibrate,
                  title: 'Vibration',
                  value: ref.kept('pad.vibration', true),
                  onChanged: (v) => ref.keep('pad.vibration', v),
                ),
                LiveSlider(
                  label: 'Stick size',
                  value: ref.kept('pad.stick_size', 60.0),
                  onChanged: (v) => ref.keep('pad.stick_size', v),
                ),
              ]),
              if (now != null)
                YfCard.rows([
                  YfRow(
                    icon: Ph.magicWand,
                    title: 'Move and resize buttons',
                    detail: 'Drag them where your thumbs land',
                    trailing: InlineButton(
                      label: 'Edit',
                      onTap: () => context.push('/layouts/${now.id}'),
                    ),
                    onTap: () => context.push('/layouts/${now.id}'),
                  ),
                  YfRow(
                    icon: Ph.shareNetwork,
                    title: 'Share this layout',
                    detail: 'Friends scan a code',
                    onTap: () => _share(context, now),
                  ),
                ]),
            ],
          );
        },
      ),
    );
  }
}
