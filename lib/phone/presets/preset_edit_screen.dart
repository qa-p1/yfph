import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/ui/parts.dart';

/// Preset editor (`PresetEdit.png`): name, colour swatch, roles with reorder, triggers.
class PresetEditScreen extends ConsumerStatefulWidget {
  const PresetEditScreen({super.key, required this.presetId});

  final String presetId;

  @override
  ConsumerState<PresetEditScreen> createState() => _PresetEditScreenState();
}

class _PresetEditScreenState extends ConsumerState<PresetEditScreen> {
  late TextEditingController _name;
  late String _color;
  late List<(RoleId, bool, String)> _roles;
  bool _triggerApp = true;
  bool _triggerWifi = false;
  bool _triggerNfc = false;
  bool _initialized = false;

  static const _swatches = [
    YfSwatch.cobalt,
    YfSwatch.night,
    YfSwatch.sun,
    YfSwatch.brick,
    YfSwatch.pine,
    YfSwatch.mist,
  ];

  void _init(CoreState state) {
    if (_initialized) return;
    _initialized = true;
    final existing = state.presets.where((p) => p.id == widget.presetId).firstOrNull;
    _name = TextEditingController(text: existing?.name ?? 'Late night stream');
    _color = existing?.color ?? 'cobalt';
    _roles = existing != null
        ? [for (final r in existing.roles) (r.role, true, roleMetas[r.role]?.homeSubtitle ?? '')]
        : [
            (RoleId.camera, true, 'Back camera, blurred room'),
            (RoleId.mic, true, 'Deep voice, noise removed'),
            (RoleId.deck, true, 'Streaming page'),
            (RoleId.pcSound, false, 'Off'),
          ];
  }

  @override
  void dispose() {
    if (_initialized) _name.dispose();
    super.dispose();
  }

  Future<void> _save(CoreApi core, CoreState state) async {
    final name = _name.text.trim().isEmpty ? 'Custom preset' : _name.text.trim();
    final id = widget.presetId == 'new'
        ? 'custom_${DateTime.now().millisecondsSinceEpoch}'
        : widget.presetId;
    final updated = Preset(
      id: id,
      name: name,
      icon: _roles.isNotEmpty ? _iconFor(_roles.first.$1) : 'sparkle',
      color: _color,
      builtIn: false,
      roles: [
        for (final r in _roles)
          if (r.$2) PresetRole(role: r.$1),
      ],
      nfc: _triggerNfc ? 'desk-tag' : null,
    );
    final exists = state.presets.any((p) => p.id == id);
    final list = exists
        ? [for (final p in state.presets) p.id == id ? updated : p]
        : [...state.presets, updated];
    await core.run(SavePresets(list));
    if (mounted) Navigator.of(context).maybePop();
  }

  String _iconFor(RoleId role) => switch (role) {
    RoleId.camera => 'videoCamera',
    RoleId.mic => 'microphone',
    RoleId.gamepad => 'gameController',
    RoleId.slides => 'presentationChart',
    RoleId.draw => 'penNib',
    _ => 'sparkle',
  };

  @override
  Widget build(BuildContext context) {
    final core = ref.watch(coreProvider);
    final state = ref.watch(stateProvider).value ?? core.now;
    _init(state);
    final p = context.yf;

    return YfPage(
      title: widget.presetId == 'new' ? 'New preset' : 'Edit preset',
      bottom: YfPrimaryButton(label: 'Save preset', onTap: () => _save(core, state)),
      children: [
        YfCard(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            spacing: YfSpace.m,
            children: [
              Text('Name', style: YfType.caption.copyWith(color: p.inkSoft)),
              TextField(
                controller: _name,
                style: YfType.headline.copyWith(color: p.ink),
                decoration: const InputDecoration(
                  filled: false,
                  contentPadding: EdgeInsets.zero,
                  border: InputBorder.none,
                  focusedBorder: InputBorder.none,
                ),
              ),
              Wrap(
                spacing: YfSpace.s,
                runSpacing: YfSpace.s,
                children: [
                  for (final s in _swatches)
                    YfPress(
                      onTap: () => setState(() => _color = s.name),
                      radius: YfRadii.chip,
                      color: s.color,
                      selected: _color == s.name,
                      label: 'Colour ${s.name}',
                      child: Container(
                        width: 44,
                        height: 44,
                        decoration: BoxDecoration(
                          borderRadius: BorderRadius.circular(YfRadii.chip),
                          border: _color == s.name ? Border.all(color: p.ink, width: 2.5) : null,
                        ),
                      ),
                    ),
                ],
              ),
            ],
          ),
        ),
        const YfSection('What turns on', note: 'Hold to reorder'),
        YfCard.rows([
          for (var i = 0; i < _roles.length; i++)
            YfSwitchRow(
              icon: roleMetas[_roles[i].$1]!.icon,
              title: roleMetas[_roles[i].$1]!.title,
              detail: _roles[i].$2 ? _roles[i].$3 : 'Off',
              value: _roles[i].$2,
              onChanged: (v) {
                setState(() {
                  final old = _roles[i];
                  _roles[i] = (old.$1, v, old.$3);
                });
              },
            ),
        ]),
        YfQuietButton(
          label: 'Add another role',
          icon: Ph.plus,
          onPage: true,
          onTap: () async {
            final available = [
              for (final r in homeGridRoles)
                if (!_roles.any((e) => e.$1 == r)) r,
            ];
            if (available.isEmpty) return;
            final picked = await showYfSheet<RoleId>(
              context,
              builder: (ctx) => Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.stretch,
                spacing: YfSpace.s,
                children: [
                  Text('Add a role', style: YfType.heading.copyWith(color: ctx.yf.ink)),
                  for (final r in available)
                    YfRow(
                      icon: roleMetas[r]!.icon,
                      title: roleMetas[r]!.title,
                      detail: roleMetas[r]!.homeSubtitle,
                      onTap: () => Navigator.of(ctx).pop(r),
                    ),
                ],
              ),
            );
            if (picked != null && mounted) {
              setState(() => _roles.add((picked, true, roleMetas[picked]!.homeSubtitle)));
            }
          },
        ),
        const YfSection('Start it when'),
        YfCard.rows([
          YfSwitchRow(
            icon: Ph.appWindow,
            title: 'OBS opens on Desk PC',
            value: _triggerApp,
            onChanged: (v) => setState(() => _triggerApp = v),
          ),
          YfSwitchRow(
            icon: Ph.wifiHigh,
            title: 'I join home Wi-Fi',
            value: _triggerWifi,
            onChanged: (v) => setState(() => _triggerWifi = v),
          ),
          if (state.me.kind != DeviceKind.ios)
            YfSwitchRow(
              icon: Ph.contactlessPayment,
              title: 'I tap an NFC tag',
              detail: 'Android only',
              value: _triggerNfc,
              onChanged: (v) => setState(() => _triggerNfc = v),
            ),
        ]),
      ],
    );
  }
}
