import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/desk/on_phone.dart';
import 'package:yfph/ui/camera_parts.dart';
import 'package:yfph/ui/parts.dart';
import 'package:yfph/ui/sample_desk.dart';

/// All phones, what is in use, and the presets (`PCHome.png`).
class PcHomeScreen extends ConsumerWidget {
  const PcHomeScreen({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final core = ref.watch(coreProvider);
    final state = ref.live;
    final p = context.yf;
    final phones = state.devices.where((d) => d.kind.isPhone).toList();
    final needed = state.setup.where((s) => s.state != SetupState.ok).toList();

    return YfPage(
      title: 'Your desk',
      back: false,
      maxWidth: 1120,
      actions: [
        if (state.anyRoleLive)
          InlineButton(
            label: 'Stop all',
            icon: Ph.stop,
            danger: true,
            onPage: true,
            onTap: () => tryIt(context, () => core.run(const StopAll())),
          ),
      ],
      children: [
        if (state.problem != null)
          FailureCard(failure: state.problem!, onFix: () => core.run(const ShowPairing())),
        if (needed.isNotEmpty)
          YfCard.rows([
            for (final item in needed)
              YfRow(
                icon: Ph.wrench,
                title: item.title,
                detail: item.why,
                trailing: InlineButton(
                  label: item.state == SetupState.broken ? 'Repair' : 'Set up',
                  primary: true,
                  onTap: () => tryIt(context, () => core.run(RunSetup(item.id))),
                ),
              ),
          ]),
        if (phones.isEmpty)
          YfEmpty(
            icon: Ph.deviceMobile,
            title: 'No phone paired yet',
            detail:
                'Pair a phone or tablet to turn it into a webcam, mic, touchpad, or second screen.',
            action: YfPrimaryButton(
              label: 'Pair a phone',
              icon: Ph.qrCode,
              onTap: () => context.go('/desk/pair'),
            ),
          )
        else
          _TwoWide([
            for (final phone in phones)
              _PhoneCard(phone: phone, roles: state.roles[phone.id] ?? const {}),
            _InUse(state: state),
          ]),
        const YfSection('Presets'),
        LayoutBuilder(
          builder: (context, box) {
            final columns = (box.maxWidth / 148).floor().clamp(2, 6);
            final w = (box.maxWidth - YfSpace.cards * (columns - 1)) / columns;
            return Wrap(
              spacing: YfSpace.cards,
              runSpacing: YfSpace.cards,
              children: [
                for (final preset in state.presets)
                  PresetTile(
                    preset: preset,
                    width: w,
                    running: state.runningPreset == preset.id,
                    onTap: () => tryIt(
                      context,
                      () => core.run(
                        state.runningPreset == preset.id
                            ? const StopPreset()
                            : StartPreset(preset.id),
                      ),
                    ),
                    onLongPress: () => context.push('/desk/presets/${preset.id}'),
                  ),
                SizedBox(
                  width: w,
                  child: YfTile(
                    label: 'New',
                    icon: Ph.plus,
                    color: p.surface,
                    onColor: p.ink,
                    height: 112,
                    onTap: () => context.push('/desk/presets/new'),
                  ),
                ),
              ],
            );
          },
        ),
      ],
    );
  }
}

/// Cards in two columns, or in one where there is no room.
class _TwoWide extends StatelessWidget {
  const _TwoWide(this.cards);

  final List<Widget> cards;

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, box) {
      final wide = box.maxWidth >= MediaQuery.textScalerOf(context).scale(720);
      return Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.cards,
        children: wide
            ? [
                for (var i = 0; i < cards.length; i += 2)
                  Row(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    spacing: YfSpace.cards,
                    children: [
                      Expanded(child: cards[i]),
                      Expanded(
                        child: i + 1 < cards.length ? cards[i + 1] : const SizedBox.shrink(),
                      ),
                    ],
                  ),
              ]
            : cards,
      );
    },
  );
}

/// What a phone can do for this computer. With a page it opens there, else it starts from here.
typedef _Job = ({String label, IconData icon, RoleId? role, String? page});

const List<_Job> _jobs = [
  (label: 'Webcam', icon: Ph.videoCamera, role: RoleId.camera, page: null),
  (label: 'Mic', icon: Ph.microphone, role: RoleId.mic, page: null),
  (label: 'PC sound on the phone', icon: Ph.headphones, role: RoleId.pcSound, page: null),
  (label: 'Phone sound here', icon: Ph.speakerHigh, role: RoleId.phoneSound, page: null),
  (label: 'Its screen here', icon: Ph.deviceMobile, role: RoleId.phoneScreen, page: null),
  (label: 'Second screen', icon: Ph.monitor, role: null, page: 'extended'),
  (label: 'Touchpad', icon: Ph.cursor, role: null, page: 'touchpad'),
  (label: 'Keyboard', icon: Ph.keyboard, role: null, page: 'keyboard'),
  (label: 'Deck', icon: Ph.squaresFour, role: null, page: 'deck'),
  (label: 'Gamepad', icon: Ph.gameController, role: null, page: 'gamepad'),
  (label: 'Drawing tablet', icon: Ph.penNib, role: null, page: 'draw'),
  (label: 'Document camera', icon: Ph.fileText, role: null, page: 'scan'),
  (label: 'Slides', icon: Ph.presentationChart, role: null, page: 'slides'),
];

bool _on(RoleStatus? r) => r?.run == RoleRun.on || r?.run == RoleRun.starting;

class _PhoneCard extends ConsumerWidget {
  const _PhoneCard({required this.phone, required this.roles});

  final Device phone;
  final Map<RoleId, RoleStatus> roles;

  Future<void> _give(BuildContext context, CoreApi core) => showYfSheet<void>(
    context,
    builder: (sheet) => Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.m,
      children: [
        Text('Give ${phone.name} a job', style: YfType.heading.copyWith(color: sheet.yf.ink)),
        YfCard.rows([
          for (final j in _jobs)
            if (j.role == null || phone.can.isEmpty || phone.can.contains(j.role))
              YfRow(
                icon: j.icon,
                title: j.label,
                trailing: _on(roles[j.role]) ? const YfLive('Live') : null,
                onTap: () {
                  Navigator.of(sheet).pop();
                  final page = j.page;
                  if (page != null) {
                    unawaited(openOnPhone(context, core, phone, page));
                  } else {
                    unawaited(
                      tryIt(
                        context,
                        () => core.run(
                          _on(roles[j.role])
                              ? StopRole(phone.id, j.role!)
                              : StartRole(phone.id, j.role!),
                        ),
                      ),
                    );
                  }
                },
              ),
        ]),
      ],
    ),
  );

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final p = context.yf;
    final live = [
      for (final r in roles.entries)
        if (_on(r.value)) r.key,
    ];
    final there = phone.link == LinkStatus.connected;
    final how = [
      if (phone.pingMs != null && phone.via != null && there)
        '${phone.pingMs} ms over ${phone.via}'
      else
        switch (phone.link) {
          LinkStatus.connected => 'Ready',
          LinkStatus.reconnecting || LinkStatus.connecting => 'Coming back',
          _ => 'Away',
        },
      if (phone.battery != null && there)
        phone.charging ? '${phone.battery}% and charging' : '${phone.battery}%',
    ].join(', ');

    final inside = Padding(
      padding: const EdgeInsets.all(YfSpace.l),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        spacing: YfSpace.l,
        children: [
          Container(
            width: MediaQuery.sizeOf(context).width < 420 ? 72 : 104,
            height: 196,
            decoration: BoxDecoration(
              color: YfSwatch.night.color,
              borderRadius: BorderRadius.circular(YfRadii.card),
              border: Border.all(color: YfSwatch.night.color, width: 6),
            ),
            clipBehavior: Clip.antiAlias,
            child: ClipRRect(
              borderRadius: BorderRadius.circular(YfRadii.chip),
              child: live.contains(RoleId.camera) || live.contains(RoleId.scan)
                  ? LookPicture(
                      id: phone.id,
                      sample: live.contains(RoleId.scan)
                          ? const SampleDesk()
                          : const SamplePicture(),
                    )
                  : _Sleeping(there: there),
            ),
          ),
          Expanded(
            child: ConstrainedBox(
              constraints: const BoxConstraints(minHeight: 196),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                mainAxisAlignment: MainAxisAlignment.spaceBetween,
                spacing: YfSpace.m,
                children: [
                  Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    spacing: YfSpace.s,
                    children: [
                      Text(phone.name, style: YfType.title.copyWith(color: p.ink)),
                      Text(how, style: YfType.body.copyWith(color: p.inkSoft)),
                      if (live.isNotEmpty)
                        Wrap(
                          spacing: YfSpace.s,
                          runSpacing: YfSpace.s,
                          children: [
                            for (final r in live)
                              YfPill(
                                roleMetas[r]?.title ?? r.wire,
                                icon: roleMetas[r]?.icon,
                                accent: true,
                              ),
                          ],
                        ),
                    ],
                  ),
                  if (there)
                    InlineButton(
                      label: 'Give it a job',
                      icon: Ph.plus,
                      onTap: () => unawaited(_give(context, ref.read(coreProvider))),
                    )
                  else
                    Text(
                      'It comes back by itself when yfph is open there.',
                      style: YfType.caption.copyWith(color: p.inkSoft),
                    ),
                ],
              ),
            ),
          ),
        ],
      ),
    );
    return YfCard(
      padding: EdgeInsets.zero,
      child: live.isEmpty ? inside : YfTide(fraction: 0.72, child: inside),
    );
  }
}

/// The screen of a phone with nothing to show: the time.
class _Sleeping extends StatefulWidget {
  const _Sleeping({required this.there});

  final bool there;

  @override
  State<_Sleeping> createState() => _SleepingState();
}

class _SleepingState extends State<_Sleeping> {
  Timer? _next;

  @override
  void initState() {
    super.initState();
    _wait();
  }

  void _wait() {
    _next = Timer(Duration(seconds: 60 - DateTime.now().second), () {
      if (mounted) setState(_wait);
    });
  }

  @override
  void dispose() {
    _next?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => ColoredBox(
    color: YfSwatch.cobalt.color,
    child: Center(
      child: widget.there
          ? Text(
              MaterialLocalizations.of(context)
                  .formatTimeOfDay(TimeOfDay.now(), alwaysUse24HourFormat: true),
              style: YfType.title.copyWith(color: YfSwatch.cobalt.on),
            )
          : Icon(Ph.moon, color: YfSwatch.cobalt.on, semanticLabel: 'Away'),
    ),
  );
}

/// Everything that is live now, and that nothing else is.
class _InUse extends StatelessWidget {
  const _InUse({required this.state});

  final CoreState state;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final live = [
      for (final d in state.roles.entries)
        for (final r in d.value.entries)
          if (r.value.run == RoleRun.on)
            (state.devices.where((x) => x.id == d.key).firstOrNull, r.key, r.value),
    ];
    final camera = state.me.kind == DeviceKind.macos ? 'OBS Virtual Camera' : 'yfph Camera';

    (String, String?) words(Device? d, RoleId id, RoleStatus r) {
      final from = d?.name ?? 'A phone';
      final by = r.usedBy;
      return switch (id) {
        RoleId.camera => (
          by == null ? '$camera is on' : '$by is using $camera',
          by == null
              ? '$from, no app uses it yet'
              : '${r.settings.num0('res', 1080).round()}p, '
                    '${r.settings.num0('fps', 30).round()} fps',
        ),
        RoleId.mic => (
          by == null ? 'yfph Mic is on' : '$by is using yfph Mic',
          r.settings.yes('muted')
              ? 'Muted'
              : by == null
              ? '$from, no app uses it yet'
              : r.settings.yes('denoise', or: true)
              ? 'Noise removed'
              : 'As it is',
        ),
        _ => (roleMetas[id]?.title ?? id.wire, from),
      };
    }

    return YfCard(
      padding: const EdgeInsets.all(YfSpace.l),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          Text('In use right now', style: YfType.title.copyWith(color: p.ink)),
          for (final (d, id, r) in live)
            YfRow(
              icon: roleMetas[id]?.icon ?? Ph.deviceMobile,
              title: words(d, id, r).$1,
              detail: words(d, id, r).$2,
              trailing: const YfLive('Live'),
            ),
          YfRow(
            icon: Ph.shieldCheck,
            title: live.isEmpty
                ? 'Nothing is watching or listening'
                : 'Nothing else is watching or listening',
          ),
        ],
      ),
    );
  }
}
