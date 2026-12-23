import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:qr_flutter/qr_flutter.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';

class _PartySeat {
  const _PartySeat({
    required this.number,
    required this.detail,
    required this.icon,
    required this.colorKey,
    this.isHost = false,
  });

  final int number;
  final String detail;
  final IconData icon;
  final String colorKey;
  final bool isHost;
}

/// Party mode browser multiplayer lobby screen (`Party.png`, always dark, G4).
class PartyScreen extends ConsumerStatefulWidget {
  const PartyScreen({super.key});

  @override
  ConsumerState<PartyScreen> createState() => _PartyScreenState();
}

class _PartyScreenState extends ConsumerState<PartyScreen> {
  String _mode = 'Full gamepad';
  bool _letFriendsPick = true;
  bool _buzzerLocks = true;
  bool _started = false;
  final List<_PartySeat> _players = [
    const _PartySeat(
      number: 1,
      detail: 'You, gamepad',
      icon: Ph.gameController,
      colorKey: 'accent',
      isHost: true,
    ),
    const _PartySeat(number: 2, detail: 'Wheel', icon: Ph.steeringWheel, colorKey: 'sun'),
    const _PartySeat(number: 3, detail: 'Two buttons', icon: Ph.dotsNine, colorKey: 'pine'),
    const _PartySeat(number: 4, detail: 'Joining...', icon: Ph.hourglass, colorKey: 'brick'),
  ];

  void _removePlayer(_PartySeat seat) {
    if (seat.isHost) return;
    setState(() => _players.removeWhere((e) => e.number == seat.number));
    ScaffoldMessenger.of(context)
      ..hideCurrentSnackBar()
      ..showSnackBar(SnackBar(content: Text('Removed Player ${seat.number}')));
  }

  @override
  Widget build(BuildContext context) {
    final core = ref.watch(coreProvider);
    final state = ref.watch(stateProvider).value ?? core.now;
    const joinUrl = 'http://192.168.1.42:47120/?k=yfph_party_session_key';

    return Theme(
      data: yfTheme(YfBrand.yfph.dark),
      child: Builder(
        builder: (context) {
          final p = context.yf;
          (Color, Color) seatColors(String key) => switch (key) {
            'sun' => (YfSwatch.sun.color, YfSwatch.sun.on),
            'pine' => (YfSwatch.pine.color, YfSwatch.pine.on),
            'brick' => (YfSwatch.brick.color, YfSwatch.brick.on),
            _ => (p.accent, p.onAccent),
          };

          return YfPage(
            title: 'Party mode',
            actions: [YfPill('${_players.length} of 8', accent: true)],
            children: [
              // QR join card
              YfCard(
                child: LayoutBuilder(
                  builder: (context, box) {
                    final qr = Container(
                      padding: const EdgeInsets.all(YfSpace.s),
                      decoration: BoxDecoration(
                        color: YfBrand.yfph.light.surface,
                        borderRadius: BorderRadius.circular(YfRadii.chip),
                      ),
                      child: QrImageView(
                        data: joinUrl,
                        size: 112,
                        eyeStyle: QrEyeStyle(color: YfBrand.yfph.light.ink),
                        dataModuleStyle: QrDataModuleStyle(color: YfBrand.yfph.light.ink),
                      ),
                    );
                    final copy = Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      spacing: YfSpace.xs,
                      children: [
                        Text('Friends scan to play', style: YfType.title.copyWith(color: p.ink)),
                        Text(
                          'Opens in their browser, so nobody installs anything.',
                          style: YfType.caption.copyWith(color: p.inkSoft),
                        ),
                      ],
                    );
                    if (box.maxWidth < 290) {
                      return Column(spacing: YfSpace.m, children: [qr, copy]);
                    }
                    return Row(
                      spacing: YfSpace.l,
                      children: [
                        qr,
                        Expanded(child: copy),
                      ],
                    );
                  },
                ),
              ),

              // 2-column player cards
              GridView.count(
                crossAxisCount: 2,
                mainAxisSpacing: YfSpace.cards,
                crossAxisSpacing: YfSpace.cards,
                childAspectRatio: 1.35,
                shrinkWrap: true,
                physics: const NeverScrollableScrollPhysics(),
                children: [
                  for (final seat in _players)
                    YfTile(
                      label: 'Player ${seat.number}',
                      detail: seat.detail,
                      icon: seat.icon,
                      color: seatColors(seat.colorKey).$1,
                      onColor: seatColors(seat.colorKey).$2,
                      onTap: () => _removePlayer(seat),
                    ),
                ],
              ),

              const YfSection('Everyone gets'),
              YfChips<String>(
                value: _mode,
                choices: const [
                  YfChoice('Full gamepad', 'Full gamepad'),
                  YfChoice('Two buttons', 'Two buttons'),
                  YfChoice('Buzzer', 'Buzzer'),
                  YfChoice('Drawing pad', 'Drawing pad'),
                ],
                onChanged: (m) => setState(() => _mode = m),
              ),

              YfCard.rows([
                YfSwitchRow(
                  icon: Ph.users,
                  title: 'Let friends pick their layout',
                  value: _letFriendsPick,
                  onChanged: (v) => setState(() => _letFriendsPick = v),
                ),
                YfSwitchRow(
                  icon: Ph.bell,
                  title: 'Buzzer locks after first press',
                  value: _buzzerLocks,
                  onChanged: (v) => setState(() => _buzzerLocks = v),
                ),
              ]),

              YfPrimaryButton(
                icon: _started ? Ph.stop : Ph.play,
                label: _started ? 'Stop the party' : 'Start the game',
                trailing: '${_players.length} players',
                onTap: () {
                  setState(() => _started = !_started);
                  if (_started) {
                    core.run(StartRole(state.me.id, RoleId.gamepad, {'party_mode': _mode}));
                  } else {
                    core.run(StopRole(state.me.id, RoleId.gamepad));
                  }
                },
              ),
            ],
          );
        },
      ),
    );
  }
}
