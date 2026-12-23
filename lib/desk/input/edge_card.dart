import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/ui/parts.dart';

/// This computer in the line of devices.
const _me = 'me';

/// One keyboard and mouse for all devices: the line they stand in, and how to add one.
class EdgeCard extends ConsumerWidget {
  const EdgeCard({super.key});

  static List<String> _order(Map<String, Object?>? v) => [
    for (final o in v?['order'] as List<Object?>? ?? const [_me]) '$o',
  ];

  void _set(WidgetRef ref, List<String> order) {
    ref.read(topicProvider('edge').notifier).show({'order': order});
    ref.read(coreProvider).hint('edge.set', {'order': order});
  }

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final p = context.yf;
    final s = ref.live;
    final v = ref.watch(topicProvider('edge'));
    final order = _order(v);
    final can = v?['can'] as Map<String, Object?>? ?? const {};
    final at = v?.str('at') ?? '';
    final why = v?.str('why') ?? '';
    final computers = s.devices.any((d) => d.kind.isComputer);

    return YfCard(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          Text('One keyboard, all your devices', style: YfType.title.copyWith(color: p.ink)),
          Text(
            order.length < 2
                ? 'Add another computer or an Android phone. Then push the pointer past the edge of '
                      'the screen and it moves there, with the keyboard.'
                : 'Push the pointer past the edge of the screen and it moves to the next device. '
                      'Ctrl Alt Home brings it back.',
            style: YfType.body.copyWith(color: p.inkSoft),
          ),
          Container(
            height: 150,
            decoration: BoxDecoration(
              color: p.raised,
              borderRadius: BorderRadius.circular(YfRadii.card),
            ),
            child: Center(
              child: ReorderableListView.builder(
                scrollDirection: Axis.horizontal,
                shrinkWrap: true,
                buildDefaultDragHandles: false,
                padding: const EdgeInsets.symmetric(horizontal: YfSpace.l),
                itemCount: order.length,
                proxyDecorator: (child, _, _) => Material(color: p.raised, child: child),
                onReorderItem: (from, to) {
                  final o = [...order];
                  o.insert(to, o.removeAt(from));
                  _set(ref, o);
                },
                itemBuilder: (context, i) {
                  final id = order[i];
                  final d = id == _me ? s.me : s.devices.where((d) => d.id == id).firstOrNull;
                  final ready = id == _me || can[id] == true;
                  return ReorderableDragStartListener(
                    key: ValueKey(id),
                    index: i,
                    child: Row(
                      children: [
                        if (i > 0)
                          Padding(
                            padding: const EdgeInsets.symmetric(horizontal: YfSpace.m),
                            child: Icon(
                              Ph.arrowRight,
                              size: 18,
                              color: p.accentText,
                              semanticLabel: 'then',
                            ),
                          ),
                        _Box(
                          name: d?.name ?? 'Away',
                          phone: d?.kind.isPhone ?? false,
                          me: id == _me,
                          here: at == id || (at.isEmpty && id == _me && order.length > 1),
                          note: ready
                              ? null
                              : d?.link != LinkStatus.connected
                              ? 'Away'
                              : 'Not allowed yet',
                          onTap: () => unawaited(_open(context, ref, order, i, d, ready)),
                        ),
                      ],
                    ),
                  );
                },
              ),
            ),
          ),
          if (why.isNotEmpty)
            Text(why, style: YfType.caption.copyWith(color: p.warn))
          else
            Text(
              'Typing on a phone this way is Android only.',
              style: YfType.caption.copyWith(color: p.inkSoft),
            ),
          YfQuietButton(
            label: 'Add a device to the line',
            icon: Ph.plus,
            onTap: () => unawaited(
              showYfSheet<void>(
                context,
                builder: (_) => _AddSheet(
                  onAdd: (id) => _set(ref, [..._order(ref.read(topicProvider('edge'))), id]),
                ),
              ),
            ),
          ),
          if (computers)
            YfSwitchRow(
              icon: Ph.cursor,
              title: 'Paired computers may lead this one',
              value: v?.yes('allow', or: true) ?? true,
              onChanged: (on) {
                ref.read(topicProvider('edge').notifier).show({'allow': on});
                ref.read(coreProvider).hint('edge.allow', {'on': on});
              },
            ),
        ],
      ),
    );
  }

  Future<void> _open(
    BuildContext context,
    WidgetRef ref,
    List<String> order,
    int i,
    Device? d,
    bool ready,
  ) => showYfSheet<void>(
    context,
    builder: (sheet) {
      void move(int by) {
        final o = [...order];
        final id = o.removeAt(i);
        o.insert(i + by, id);
        _set(ref, o);
        Navigator.of(sheet).pop();
      }

      final id = order[i];
      return Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          Text(d?.name ?? 'Away', style: YfType.heading.copyWith(color: sheet.yf.ink)),
          if (id != _me && !ready && d != null && d.kind.isPhone && d.link == LinkStatus.connected)
            YfPrimaryButton(
              label: 'Allow it on the phone',
              icon: Ph.deviceMobile,
              onTap: () async {
                final core = ref.read(coreProvider);
                final ok = await tryIt(
                  context,
                  () => core.ask('phone.settings', {'page': 'touch'}, d.id),
                );
                if (!sheet.mounted) return;
                Navigator.of(sheet).pop();
                if (ok && context.mounted) {
                  say(context, 'Switch on yfph under Accessibility on ${d.name}.');
                }
              },
            ),
          if (id != _me &&
              !ready &&
              d != null &&
              d.kind.isComputer &&
              d.link == LinkStatus.connected)
            Text(
              'Allow it there: Keys and mouse, “Paired computers may lead this one”.',
              style: YfType.body.copyWith(color: sheet.yf.inkSoft),
            ),
          YfCard.rows([
            if (i > 0) YfRow(icon: Ph.arrowLeft, title: 'Move left', onTap: () => move(-1)),
            if (i < order.length - 1)
              YfRow(icon: Ph.arrowRight, title: 'Move right', onTap: () => move(1)),
            if (id != _me)
              YfRow(
                icon: Ph.x,
                title: 'Take it out of the line',
                onTap: () {
                  _set(ref, [...order]..removeAt(i));
                  Navigator.of(sheet).pop();
                },
              ),
          ]),
          if (order.length < 2)
            Text(
              'This is the computer you sit at.',
              style: YfType.body.copyWith(color: sheet.yf.inkSoft),
            ),
        ],
      );
    },
  );
}

class _Box extends StatelessWidget {
  const _Box({
    required this.name,
    required this.phone,
    required this.me,
    required this.here,
    required this.note,
    required this.onTap,
  });

  final String name;
  final bool phone;
  final bool me;

  /// The pointer is on it now.
  final bool here;
  final String? note;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final away = note != null;
    final colour = me
        ? YfSwatch.night.color
        : away
        ? p.surface
        : p.accent;
    final on = me
        ? YfSwatch.night.on
        : away
        ? p.inkSoft
        : p.onAccent;
    return Center(
      child: YfPress(
        onTap: onTap,
        radius: YfRadii.card,
        color: colour,
        label: [name, ?note, if (here) 'the pointer is here'].join(', '),
        child: SizedBox(
          width: phone ? 76 : (me ? 148 : 120),
          height: phone ? 118 : (me ? 112 : 92),
          child: Padding(
            padding: const EdgeInsets.all(YfSpace.s),
            child: Column(
              mainAxisAlignment: MainAxisAlignment.center,
              spacing: YfSpace.xs,
              children: [
                if (here) Icon(Ph.cursor, size: 18, color: on),
                Text(
                  name,
                  maxLines: 2,
                  textAlign: TextAlign.center,
                  overflow: TextOverflow.ellipsis,
                  style: YfType.caption.copyWith(color: on, fontWeight: FontWeight.w600),
                ),
                if (note != null)
                  Text(
                    note!,
                    maxLines: 2,
                    textAlign: TextAlign.center,
                    style: YfType.caption.copyWith(color: on),
                  ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

/// Known devices, and computers nearby that are not paired yet.
class _AddSheet extends ConsumerStatefulWidget {
  const _AddSheet({required this.onAdd});

  final ValueChanged<String> onAdd;

  @override
  ConsumerState<_AddSheet> createState() => _AddSheetState();
}

class _AddSheetState extends ConsumerState<_AddSheet> {
  /// The computer that is being paired.
  String? _new;
  bool _busy = false;
  String? _why;
  final _field = GlobalKey<CodeFieldState>();

  Future<void> _pair(FoundDevice d, String code) async {
    setState(() {
      _busy = true;
      _why = null;
    });
    try {
      await ref.read(coreProvider).run(PairWithCode(d, code));
      widget.onAdd(d.id);
      if (mounted) Navigator.of(context).pop();
    } on AppFailure catch (f) {
      if (!mounted) return;
      setState(() => _why = f.message);
      _field.currentState?.clear();
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final s = ref.live;
    final v = ref.watch(topicProvider('edge'));
    final order = EdgeCard._order(v);
    final near = [
      for (final m in v?.maps('near') ?? const <Map<String, Object?>>[]) FoundDevice.fromJson(m),
    ];
    final known = [
      for (final d in s.devices)
        if (!order.contains(d.id) && (d.kind.isComputer || d.kind == DeviceKind.android)) d,
    ];
    final now = near.where((d) => d.id == _new).firstOrNull;
    if (now != null) {
      return Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          Text('Connect ${now.name}', style: YfType.heading.copyWith(color: p.ink)),
          Text(
            now.session == null
                ? 'Open yfph on ${now.name} and click “Add a device” there. It shows a code.'
                : 'Type the code that ${now.name} shows.',
            style: YfType.body.copyWith(color: p.inkSoft),
          ),
          if (now.session != null)
            CodeField(key: _field, enabled: !_busy, onFull: (code) => unawaited(_pair(now, code)))
          else
            const LinearProgressIndicator(),
          if (_why != null) Text(_why!, style: YfType.body.copyWith(color: p.warn)),
          YfQuietButton(label: 'Back', onTap: () => setState(() => _new = null)),
        ],
      );
    }
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.m,
      children: [
        Text('Add to the line', style: YfType.heading.copyWith(color: p.ink)),
        if (known.isNotEmpty)
          YfCard.rows([
            for (final d in known)
              YfRow(
                icon: d.kind.isPhone ? Ph.deviceMobile : Ph.desktop,
                title: d.name,
                detail: d.link == LinkStatus.connected ? 'Connected' : 'Away now',
                onTap: () {
                  widget.onAdd(d.id);
                  Navigator.of(context).pop();
                },
              ),
          ]),
        const YfSection('Computers nearby'),
        if (near.isEmpty)
          Text(
            'Open yfph on the other computer, in the same network. It appears here by itself.',
            style: YfType.body.copyWith(color: p.inkSoft),
          )
        else
          YfCard.rows([
            for (final d in near)
              YfRow(
                icon: Ph.desktop,
                title: d.name,
                detail: 'Connect it with a code',
                onTap: () => setState(() => _new = d.id),
              ),
          ]),
      ],
    );
  }
}
