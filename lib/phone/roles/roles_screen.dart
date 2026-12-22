import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/ui/parts.dart';

/// Grouped searchable catalog of every role (`Roles.png`, "Everything it can be").
class RolesScreen extends ConsumerStatefulWidget {
  const RolesScreen({super.key});

  @override
  ConsumerState<RolesScreen> createState() => _RolesScreenState();
}

class _RolesScreenState extends ConsumerState<RolesScreen> {
  final _search = TextEditingController();
  String _query = '';

  @override
  void dispose() {
    _search.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final state = ref.watch(stateProvider).value ?? ref.watch(coreProvider).now;
    final p = context.yf;
    final isIos = state.me.kind == DeviceKind.ios;

    final filtered = [
      for (final e in allRoleCatalog)
        if (e.matches(_query)) e,
    ];
    final groups = <String, List<RoleCatalogEntry>>{};
    for (final item in filtered) {
      groups.putIfAbsent(item.group, () => []).add(item);
    }

    return YfPage(
      title: 'Everything it can be',
      children: [
        TextField(
          key: const ValueKey('roles_search'),
          controller: _search,
          onChanged: (v) => setState(() => _query = v),
          decoration: InputDecoration(
            hintText: 'Find a role',
            fillColor: p.surface,
            prefixIcon: Icon(Ph.magnifyingGlass, color: p.inkSoft),
            suffixIcon: _query.isEmpty
                ? null
                : YfIconButton(
                    icon: Ph.x,
                    label: 'Clear search',
                    onTap: () {
                      _search.clear();
                      setState(() => _query = '');
                    },
                  ),
          ),
        ),
        if (groups.isEmpty)
          YfEmpty(
            icon: Ph.magnifyingGlass,
            title: 'No matching role',
            detail: 'Try searching for camera, mic, touchpad, gamepad or screen.',
            action: YfQuietButton(
              label: 'Show all roles',
              onPage: true,
              onTap: () {
                _search.clear();
                setState(() => _query = '');
              },
            ),
          )
        else
          for (final entry in groups.entries) ...[
            YfSection(entry.key),
            YfCard.rows([
              for (final item in entry.value)
                _buildRow(context, item, isIos: isIos, can: state.me.can),
            ]),
          ],
      ],
    );
  }

  Widget _buildRow(
    BuildContext context,
    RoleCatalogEntry item, {
    required bool isIos,
    required Set<RoleId> can,
  }) {
    final androidOnly = item.badge == 'Android only';
    final unsupported =
        (androidOnly && isIos) ||
        (item.roleId != null && can.isNotEmpty && !can.contains(item.roleId));
    return YfRow(
      icon: item.icon,
      title: item.title,
      detail: unsupported
          ? (androidOnly ? 'Not supported on iPhone or iPad' : 'Not supported on this device')
          : item.subtitle,
      trailing: item.badge != null
          ? ConstrainedBox(
              constraints: const BoxConstraints(maxWidth: 112),
              child: FittedBox(
                fit: BoxFit.scaleDown,
                alignment: AlignmentDirectional.centerEnd,
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  spacing: YfSpace.s,
                  children: [
                    YfPill(item.badge!),
                    if (!unsupported) Icon(Ph.caretRight, size: 16, color: context.yf.inkFaint),
                  ],
                ),
              ),
            )
          : null,
      onTap: unsupported ? null : () => context.push(item.route),
    );
  }
}
