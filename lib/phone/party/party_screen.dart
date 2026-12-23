import 'dart:async';

import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/ui/parts.dart';
import 'package:yfph/ui/screen_parts.dart';

/// What somebody plays with: its name, its picture, and what a player card says.
const _modes = <String, (String, IconData, String)>{
  'gamepad': ('Full gamepad', Ph.gameController, 'gamepad'),
  'two': ('Two buttons', Ph.dotsNine, 'two buttons'),
  'buzzer': ('Buzzer', Ph.bell, 'buzzer'),
  'draw': ('Drawing pad', Ph.scribbleLoop, 'drawing pad'),
  'wheel': ('Wheel', Ph.steeringWheel, 'wheel'),
};

String _capital(String s) => s.isEmpty ? s : '${s[0].toUpperCase()}${s.substring(1)}';

/// Friends scan a code and play from their browser (`Party.png`, always dark).
class PartyScreen extends ConsumerStatefulWidget {
  const PartyScreen({super.key});

  @override
  ConsumerState<PartyScreen> createState() => _PartyScreenState();
}

class _PartyScreenState extends ConsumerState<PartyScreen> {
  late final CoreApi _core = ref.read(coreProvider);
  int _winner = 0;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) _open();
    });
  }

  /// The code only works while the page is open, or while the game runs.
  void _open() {
    if (ref.read(reachableProvider) == null || _on(_role)) return;
    unawaited(ref.startRole(context, RoleId.party, const {'started': false}));
  }

  RoleStatus get _role =>
      _core.now.roles[_core.now.me.id]?[RoleId.party] ?? const RoleStatus(run: RoleRun.off);

  bool _on(RoleStatus r) => const {RoleRun.on, RoleRun.starting, RoleRun.paused}.contains(r.run);

  @override
  void dispose() {
    final r = _role;
    if (_on(r) && r.settings['started'] != true) {
      unawaited(_core.run(StopRole(_core.now.me.id, RoleId.party)).catchError((Object _) {}));
    }
    super.dispose();
  }

  void _set(Map<String, Object?> v) => ref.setRole(RoleId.party, v);

  void _start(String mode) {
    _set(const {'started': true});
    if (mode == 'gamepad' || mode == 'two' || mode == 'wheel') _play(mode);
  }

  /// The host plays with this phone, as the first controller.
  void _play(String mode) => unawaited(context.push(mode == 'wheel' ? '/wheel' : '/gamepad'));

  Future<void> _remove(int n) async {
    final yes = await ask(
      context,
      title: 'Take out player $n?',
      detail: 'The code does not let this phone in again.',
      yes: 'Take out',
    );
    if (yes && mounted) await tryIt(context, () => _core.ask('party.remove', {'n': n}));
  }

  @override
  Widget build(BuildContext context) {
    ref
      ..listen(topicProvider('party'), (_, v) {
        final w = v?.num0('winner').round() ?? 0;
        if (w != 0 && w != _winner) unawaited(HapticFeedback.heavyImpact());
        _winner = w;
      })
      ..listen(reachableProvider, (was, now) => was == null && now != null ? _open() : null);
    return DarkPage(builder: _page);
  }

  Widget _page(BuildContext context) {
    final p = context.yf;
    final pc = ref.watch(reachableProvider);
    final role = ref.myRole(RoleId.party);
    final set = ref.roleSettings(RoleId.party);
    final v = ref.watch(topicProvider('party')) ?? const <String, Object?>{};
    final mode = _modes.containsKey(set['mode']) ? set['mode']! as String : 'gamepad';
    final started = _on(role) && role.settings['started'] == true;
    final players = v.maps('players');
    final count = 1 + players.where((e) => e.yes('here')).length;
    final winner = v.num0('winner').round();
    final why = v.str('why');

    if (pc == null) {
      return const YfPage(
        title: 'Party mode',
        children: [
          YfEmpty(
            icon: Ph.confetti,
            title: 'Your computer gives the party',
            detail: 'It is not connected right now. Connect it, then friends can scan and play.',
          ),
        ],
      );
    }
    return YfPage(
      title: 'Party mode',
      actions: [YfPill('$count of 8', accent: true)],
      children: [
        if (role.run == RoleRun.failed && role.problem != null)
          FailureCard(
            failure: role.problem!,
            onFix: () => unawaited(ref.startRole(context, RoleId.party, const {'started': false})),
          ),
        if (why.isNotEmpty)
          YfCard(
            child: Text(why, style: YfType.body.copyWith(color: p.warn)),
          ),
        if (started && mode == 'buzzer')
          _First(
            winner: winner,
            onAgain: () => unawaited(tryIt(context, () => _core.ask('party.again'))),
          ),
        _Code(url: v.str('url')),
        _Seats(
          children: [
            _seat(
              1,
              'You, ${_modes[mode]!.$3}',
              _modes[mode]!.$2,
              onTap: started && const {'gamepad', 'two', 'wheel'}.contains(mode)
                  ? () => _play(mode)
                  : null,
            ),
            for (final e in players)
              _seat(
                e.num0('n').round(),
                e.yes('here')
                    ? _capital((_modes[e.str('mode')] ?? _modes['gamepad']!).$3)
                    : 'Away for a moment',
                e.yes('here') ? (_modes[e.str('mode')] ?? _modes['gamepad']!).$2 : Ph.hourglass,
                first: winner == e.num0('n').round(),
                onTap: () => unawaited(_remove(e.num0('n').round())),
              ),
          ],
        ),
        const YfSection('Everyone gets'),
        YfChips<String>(
          value: mode,
          choices: [for (final e in _modes.entries) YfChoice(e.key, e.value.$1)],
          onChanged: (m) => _set({'mode': m}),
        ),
        YfCard.rows([
          YfSwitchRow(
            icon: Ph.users,
            title: 'Let friends pick their layout',
            value: set.yes('pick', or: true),
            onChanged: (on) => _set({'pick': on}),
          ),
          YfSwitchRow(
            icon: Ph.bell,
            title: 'Buzzer locks after first press',
            value: set.yes('lock', or: true),
            onChanged: (on) => _set({'lock': on}),
          ),
        ]),
        if (started && mode == 'draw')
          YfQuietButton(
            label: 'Empty the drawing on ${ref.pcName}',
            icon: Ph.eraser,
            onTap: () => unawaited(tryIt(context, () => _core.ask('party.again'))),
          ),
        YfPrimaryButton(
          icon: started ? Ph.stop : Ph.play,
          label: started ? 'Stop the game' : 'Start the game',
          trailing: count == 1 ? '1 player' : '$count players',
          busy: role.run == RoleRun.starting,
          onTap: !_on(role)
              ? _open
              : started
              ? () => _set(const {'started': false})
              : () => _start(mode),
        ),
      ],
    );
  }

  Widget _seat(int n, String detail, IconData icon, {VoidCallback? onTap, bool first = false}) {
    final (bg, ink) = n == 1
        ? (context.yf.accent, context.yf.onAccent)
        : (playerSwatch(n).color, playerSwatch(n).on);
    return YfTile(
      label: 'Player $n',
      detail: detail,
      icon: icon,
      color: n == 1 ? YfBrand.yfph.dark.accent : bg,
      onColor: n == 1 ? YfBrand.yfph.dark.onAccent : ink,
      corner: first ? 'First' : null,
      onTap: onTap,
    );
  }
}

/// The colour of a player here, in the browser and on the board.
YfSwatch playerSwatch(int n) => const [
  YfSwatch.cobalt,
  YfSwatch.sun,
  YfSwatch.pine,
  YfSwatch.brick,
  YfSwatch.plum,
  YfSwatch.apricot,
  YfSwatch.night,
  YfSwatch.mist,
][(n - 1).clamp(0, 7)];

/// Two next to each other, or more on a tablet.
class _Seats extends StatelessWidget {
  const _Seats({required this.children});

  final List<Widget> children;

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, box) {
      final n = (box.maxWidth / MediaQuery.textScalerOf(context).scale(150)).floor().clamp(1, 4);
      final w = (box.maxWidth - YfSpace.cards * (n - 1)) / n;
      return Wrap(
        spacing: YfSpace.cards,
        runSpacing: YfSpace.cards,
        children: [for (final c in children) SizedBox(width: w, child: c)],
      );
    },
  );
}

class _Code extends StatelessWidget {
  const _Code({required this.url});

  final String url;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final words = Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      spacing: YfSpace.xs,
      children: [
        Text('Friends scan to play', style: YfType.title.copyWith(color: p.ink)),
        Text(
          'Opens in their browser, so nobody installs anything. They need the same Wi-Fi.',
          style: YfType.caption.copyWith(color: p.inkSoft),
        ),
        if (url.isNotEmpty)
          InlineButton(
            label: 'Copy link',
            icon: Ph.copy,
            onTap: () {
              unawaited(Clipboard.setData(ClipboardData(text: url)));
              say(context, 'Copied. Send it to somebody in the same Wi-Fi.');
            },
          ),
      ],
    );
    final code = url.isEmpty
        ? SizedBox.square(
            dimension: 140,
            child: Center(child: CircularProgressIndicator(color: p.accent)),
          )
        : LinkCode(url, label: 'Code for the party', size: 108);
    return YfCard(
      child: LayoutBuilder(
        builder: (context, box) => box.maxWidth < MediaQuery.textScalerOf(context).scale(290)
            ? Column(spacing: YfSpace.m, children: [code, words])
            : Row(
                spacing: YfSpace.l,
                children: [
                  code,
                  Expanded(child: words),
                ],
              ),
      ),
    );
  }
}

/// Who pressed the buzzer first, large enough for the whole table.
class _First extends StatelessWidget {
  const _First({required this.winner, required this.onAgain});

  final int winner;
  final VoidCallback onAgain;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final s = winner == 0 ? null : playerSwatch(winner);
    return AnimatedContainer(
      duration: const Duration(milliseconds: 160),
      padding: const EdgeInsets.all(YfSpace.l),
      decoration: BoxDecoration(
        color: s?.color ?? p.surface,
        borderRadius: BorderRadius.circular(YfRadii.picture),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          Semantics(
            liveRegion: true,
            child: Text(
              s == null ? 'Who is first?' : 'Player $winner was first',
              textAlign: TextAlign.center,
              style: YfType.headline.copyWith(color: s?.on ?? p.ink),
            ),
          ),
          if (s != null) YfQuietButton(label: 'Next question', icon: Ph.arrowRight, onTap: onAgain),
        ],
      ),
    );
  }
}
