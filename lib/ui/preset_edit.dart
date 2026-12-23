import 'dart:async';
import 'dart:convert';

import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/rules.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/ui/icon_picker.dart';
import 'package:yfph/ui/parts.dart';
import 'package:yfph/ui/preset_parts.dart';
import 'package:yfph/ui/rule_parts.dart';
import 'package:yfph/ui/steps.dart';

/// The presets as they come with yfph.
final builtInPresetsProvider = FutureProvider<List<Preset>>((ref) async {
  final raw = jsonDecode(await rootBundle.loadString('assets/presets.json')) as List<Object?>;
  return [for (final p in raw) Preset.fromJson(p! as Map<String, Object?>)];
});

/// What turns on together, and what starts it (`PresetEdit.png`). On the phone and the computer.
class PresetEditScreen extends ConsumerStatefulWidget {
  const PresetEditScreen({super.key, required this.presetId, this.back = true});

  /// `new` for one that is not there yet.
  final String presetId;
  final bool back;

  @override
  ConsumerState<PresetEditScreen> createState() => _PresetEditScreenState();
}

class _PresetEditScreenState extends ConsumerState<PresetEditScreen> {
  late Preset _p;
  late final bool _isNew;

  /// Roles that are listed but switched off. They are forgotten when it is saved.
  final _off = <RoleId>{};
  late final _name = TextEditingController(text: _p.name);

  /// The rules that start it, once the computer told them. Null before that.
  List<Rule>? _rules;
  List<Rule> _before = const [];

  @override
  void initState() {
    super.initState();
    final s = ref.read(coreProvider).now;
    final there = s.presets.where((p) => p.id == widget.presetId).firstOrNull;
    _isNew = there == null;
    _p =
        there ??
        Preset(
          id: 'preset${DateTime.now().millisecondsSinceEpoch}',
          name: '',
          icon: 'sparkle',
          color: 'cobalt',
          roles: const [
            PresetRole(role: RoleId.camera),
            PresetRole(role: RoleId.mic),
          ],
        );
  }

  @override
  void dispose() {
    _name.dispose();
    super.dispose();
  }

  void _set(Preset p) => setState(() => _p = p);

  void _setRole(RoleId r, Map<String, Object?> settings) => _set(
    _p.copyWith(
      roles: [for (final x in _p.roles) x.role == r ? PresetRole(role: r, settings: settings) : x],
    ),
  );

  Rule? _rule(String kind) => _rules?.where((r) => r.when['kind'] == kind).firstOrNull;

  Future<void> _trigger(String kind, bool on, {Rule? change}) async {
    final all = _rules ?? const [];
    if (!on) {
      return setState(
        () => _rules = [
          for (final r in all)
            if (r.when['kind'] != kind) r,
        ],
      );
    }
    Map<String, Object?>? when;
    switch (kind) {
      case 'app':
        final app = await editStep(context, ref, const DeckStep(kind: 'app'));
        if (app != null) when = {'kind': 'app', 'name': app.args.str('name'), 'open': true};
      case 'device':
        when = {'kind': 'device', 'id': '', 'here': true};
        final me = ref.read(coreProvider).now.me;
        if (me.kind.isPhone) when['id'] = me.id;
      case 'tag':
        final tag = await askTag(context, ref);
        if (tag != null) when = {'kind': 'tag', ...tag};
    }
    if (when == null || !mounted) return;
    setState(
      () => _rules = [
        for (final r in all)
          if (r.when['kind'] != kind) r,
        change?.copyWith(when: when) ??
            Rule(
              id: '${_p.id}_$kind',
              when: when!,
              undo: kind == 'app',
              preset: _p.id,
              then: [
                DeckStep(kind: 'yfph', args: {'do': 'preset', 'id': _p.id}),
              ],
            ),
      ],
    );
  }

  Future<void> _save() async {
    final core = ref.read(coreProvider);
    final name = _name.text.trim();
    final p = _p.copyWith(
      name: name.isEmpty ? 'My preset' : name,
      roles: [
        for (final r in _p.roles)
          if (!_off.contains(r.role)) r,
      ],
    );
    final list = core.now.presets;
    final words = RuleWords(core.now, null);
    final ok = await tryIt(context, () async {
      await core.run(
        SavePresets([
          for (final x in list) x.id == p.id ? p : x,
          if (!list.any((x) => x.id == p.id)) p,
        ]),
      );
      final now = _rules;
      if (now == null) return;
      for (final r in _before) {
        if (!now.any((n) => n.id == r.id)) await core.ask('auto.remove', {'id': r.id});
      }
      for (final r in now) {
        final named = r.copyWith(
          then: [
            DeckStep(kind: 'yfph', args: {'do': 'preset', 'id': p.id, 'name': p.name}),
          ],
        );
        await core.ask('auto.put', {'rule': named.toJson(words.when(named))});
      }
    });
    if (ok && mounted) unawaited(Navigator.of(context).maybePop());
  }

  Future<void> _addRole() async {
    final s = ref.read(coreProvider).now;
    final can = s.me.kind.isPhone ? s.me.can : const <RoleId>[];
    final got = await choose<RoleId>(context, 'What else should turn on?', [
      for (final m in roleMetas.values)
        if (!_p.roles.any((r) => r.role == m.id) && (can.isEmpty || can.contains(m.id)))
          (m.id, m.title, m.icon),
    ]);
    if (got != null && mounted) {
      _set(
        _p.copyWith(
          roles: [
            ..._p.roles,
            PresetRole(role: got),
          ],
        ),
      );
    }
  }

  Future<void> _settings(PresetRole r) => showYfSheet<void>(
    context,
    builder: (_) => _RoleSheet(
      role: r,
      onChanged: (s) => _setRole(r.role, s),
      now: ref.read(coreProvider).now.me.kind.isPhone ? ref.roleNow(r.role) : const {},
    ),
  );

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final s = ref.live;
    final auto = ref.watch(topicProvider('auto'));
    if (auto != null && _rules == null) {
      _before = [
        for (final r in auto.maps('rules'))
          if (r['preset'] == _p.id) Rule.fromJson(r),
      ];
      _rules = _before;
    }
    final words = RuleWords(s, auto);
    final pc = s.me.kind.isComputer
        ? s.me.name
        : s.devices.where((d) => d.kind.isComputer && d.active).firstOrNull?.name;
    final tags = [s.me, ...s.devices].any((d) => d.kind == DeviceKind.android);
    final app = _rule('app');
    final tag = _rule('tag');
    return YfPage(
      title: _isNew ? 'New preset' : 'Edit preset',
      back: widget.back,
      bottom: YfPrimaryButton(label: 'Save preset', onTap: () => unawaited(_save())),
      children: [
        YfCard(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            spacing: YfSpace.m,
            children: [
              Text('Name', style: YfType.caption.copyWith(color: p.inkSoft)),
              Row(
                spacing: YfSpace.m,
                children: [
                  Expanded(
                    child: TextField(
                      controller: _name,
                      maxLength: 24,
                      style: YfType.headline.copyWith(color: p.ink),
                      onTapOutside: (_) => FocusScope.of(context).unfocus(),
                      decoration: const InputDecoration(
                        filled: false,
                        counterText: '',
                        hintText: 'Late night stream',
                        contentPadding: EdgeInsets.zero,
                        border: InputBorder.none,
                        enabledBorder: InputBorder.none,
                        focusedBorder: InputBorder.none,
                      ),
                    ),
                  ),
                  YfIconButton(
                    icon: iconByName(_p.icon),
                    label: 'Choose an icon',
                    onTap: () async {
                      final got = await pickIcon(context);
                      if (got != null) _set(_p.copyWith(icon: got));
                    },
                  ),
                ],
              ),
              SwatchPicker(
                value: _p.color,
                onChanged: (c) => _set(_p.copyWith(color: c)),
              ),
            ],
          ),
        ),
        const YfSection('What turns on', note: 'Hold to reorder'),
        YfCard(
          child: ReorderableListView.builder(
            shrinkWrap: true,
            primary: false,
            physics: const NeverScrollableScrollPhysics(),
            buildDefaultDragHandles: false,
            itemCount: _p.roles.length,
            onReorderItem: (from, to) {
              final next = [..._p.roles];
              next.insert(to, next.removeAt(from));
              _set(_p.copyWith(roles: next));
            },
            proxyDecorator: (child, _, _) =>
                Material(type: MaterialType.transparency, child: child),
            itemBuilder: (context, i) {
              final r = _p.roles[i];
              final on = !_off.contains(r.role);
              final title = roleMetas[r.role]?.title ?? r.role.wire;
              return ReorderableDelayedDragStartListener(
                key: ValueKey(r.role),
                index: i,
                child: YfRow(
                  icon: roleMetas[r.role]?.icon ?? Ph.sparkle,
                  title: title,
                  detail: on ? presetDetail(r, s.deck) : 'Off',
                  onTap: on ? () => unawaited(_settings(r)) : null,
                  trailing: Semantics(
                    label: '$title on',
                    child: YfSwitch(
                      value: on,
                      onChanged: (v) => setState(() => v ? _off.remove(r.role) : _off.add(r.role)),
                    ),
                  ),
                ),
              );
            },
          ),
        ),
        YfQuietButton(
          label: 'Add another role',
          icon: Ph.plus,
          onPage: true,
          onTap: () => unawaited(_addRole()),
        ),
        const YfSection('Start it when'),
        if (_rules == null)
          Text(
            ref.watch(reachableProvider) == null
                ? 'Your computer starts presets by itself. Connect it to choose when.'
                : 'Asking your computer.',
            style: YfType.body.copyWith(color: p.inkSoft),
          )
        else
          YfCard.rows([
            YfSwitchRow(
              icon: Ph.appWindow,
              title: app == null
                  ? 'An app opens${pc == null ? '' : ' on $pc'}'
                  : '${_cap(words.event(app.when))}${pc == null ? '' : ' on $pc'}',
              detail: app == null ? null : 'Ends when it closes',
              value: app != null,
              onChanged: (v) => unawaited(_trigger('app', v)),
            ),
            YfSwitchRow(
              icon: Ph.wifiHigh,
              title: s.me.kind.isPhone ? 'I join home Wi-Fi' : 'A phone joins the Wi-Fi here',
              detail: 'The moment it finds ${pc ?? 'the computer'}',
              value: _rule('device') != null,
              onChanged: (v) => unawaited(_trigger('device', v)),
            ),
            if (tags)
              YfSwitchRow(
                icon: Ph.contactlessPayment,
                title: tag == null ? 'I tap an NFC tag' : _cap(words.event(tag.when)),
                detail: 'Android only',
                value: tag != null,
                onChanged: (v) => unawaited(_trigger('tag', v)),
              ),
          ]),
      ],
    );
  }

  static String _cap(String s) => s.isEmpty ? s : s[0].toUpperCase() + s.substring(1);
}

/// How a role is when the preset starts it.
class _RoleSheet extends ConsumerStatefulWidget {
  const _RoleSheet({required this.role, required this.onChanged, required this.now});

  final PresetRole role;
  final ValueChanged<Map<String, Object?>> onChanged;

  /// The settings that this phone uses for it.
  final Map<String, Object?> now;

  @override
  ConsumerState<_RoleSheet> createState() => _RoleSheetState();
}

class _RoleSheetState extends ConsumerState<_RoleSheet> {
  late Map<String, Object?> _s = widget.role.settings;

  void _set(Map<String, Object?> s) {
    setState(() => _s = s);
    widget.onChanged(s);
  }

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final r = widget.role.role;
    final pages = r == RoleId.deck ? ref.live.deck.pages : const <DeckPage>[];
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.m,
      children: [
        Text(roleMetas[r]?.title ?? r.wire, style: YfType.heading.copyWith(color: p.ink)),
        for (final (key, name, choices)
            in presetChoices[r] ?? const <(String, String, Map<Object, String>)>[]) ...[
          Text(name, style: YfType.caption.copyWith(color: p.inkSoft)),
          YfChips<Object?>(
            inCard: true,
            choices: [
              const YfChoice(null, 'As last time'),
              for (final c in choices.entries) YfChoice(c.key, c.value),
            ],
            value: _s[key],
            onChanged: (v) => _set({
              for (final e in _s.entries)
                if (e.key != key) e.key: e.value,
              key: ?v,
            }),
          ),
        ],
        if (pages.isNotEmpty) ...[
          Text('Page', style: YfType.caption.copyWith(color: p.inkSoft)),
          YfChips<Object?>(
            inCard: true,
            choices: [for (final x in pages) YfChoice(x.id, x.name)],
            value: _s['page'],
            onChanged: (v) => _set({..._s, 'page': v}),
          ),
        ],
        if (presetChoices[r] == null && pages.isEmpty)
          Text(
            'It starts the way you used it last.',
            style: YfType.body.copyWith(color: p.inkSoft),
          ),
        if (widget.now.isNotEmpty)
          YfQuietButton(
            label: 'Keep it the way it is now',
            icon: Ph.pushPin,
            onTap: () {
              _set(widget.now);
              say(context, 'It starts with everything you set now, voice and all.');
            },
          ),
        YfPrimaryButton(label: 'Done', onTap: () => Navigator.of(context).pop()),
      ],
    );
  }
}
