import 'dart:async';
import 'dart:typed_data';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/phone_system.dart';
import 'package:yfph/ui/parts.dart';

/// This phone on the computer: its screen, its sound, and which apps may show their notifications
/// there. Everything starts here or on the computer, and stops here with one tap.
class OnPcScreen extends ConsumerStatefulWidget {
  const OnPcScreen({super.key, this.system});

  final PhoneSystem? system;

  @override
  ConsumerState<OnPcScreen> createState() => _OnPcScreenState();
}

class _OnPcScreenState extends ConsumerState<OnPcScreen> with WidgetsBindingObserver {
  PhoneSystem get _system => widget.system ?? PhoneSystem.instance;
  bool? _touch;
  bool? _notes;

  /// The apps with a notification right now: id, name and picture.
  final _apps = <String, (String, Uint8List?)>{};

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    unawaited(_look());
  }

  /// Back from the settings of Android.
  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state == AppLifecycleState.resumed) unawaited(_look());
  }

  Future<void> _look() async {
    final can = await _system.call<Map<Object?, Object?>>('access');
    final all = can?['notes'] == true ? await _system.call<List<Object?>>('notes') : null;
    if (!mounted) return;
    setState(() {
      _touch = can?['touch'] == true;
      _notes = can?['notes'] == true;
      for (final n in all ?? const <Object?>[]) {
        if (n is Map) _apps['${n['id']}'] = ('${n['app']}', n['icon'] as Uint8List?);
      }
    });
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    super.dispose();
  }

  void _open(String page) => unawaited(_system.call<void>('settings', page));

  void _allow(String id, String name, bool on) {
    final off = Map.of(_off);
    on ? off.remove(id) : off[id] = name;
    ref.keep('notes.off', off.keys.toList());
    ref.keep('notes.off_names', off);
  }

  /// The apps that stay on the phone, with their names.
  Map<String, String> get _off => {
    for (final e in ref.kept<Map<String, Object?>>('notes.off_names', const {}).entries)
      e.key: '${e.value}',
  };

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final android = ref.live.me.kind == DeviceKind.android;
    if (!android) {
      return const YfPage(
        title: 'Phone on the PC',
        actions: [YfPill('Android only')],
        children: [
          YfCard(
            child: YfEmpty(
              icon: Ph.deviceMobile,
              title: 'This needs an Android phone',
              detail:
                  'iPhone lets no app show or touch its screen, or read notifications. Everything else '
                  'works.',
            ),
          ),
        ],
      );
    }
    final off = _off;
    final apps = {
      ..._apps,
      for (final e in off.entries)
        if (!_apps.containsKey(e.key)) e.key: (e.value, null),
    };
    return YfPage(
      title: 'Phone on the PC',
      actions: const [YfPill('Android only')],
      children: [
        _Share(
          role: RoleId.phoneScreen,
          icon: Ph.deviceMobileCamera,
          off: 'Show this screen on the PC',
          offDetail: 'Android asks you first, each time',
          on: 'Your computer sees this screen',
        ),
        _Share(
          role: RoleId.phoneSound,
          icon: Ph.speakerHigh,
          off: 'Play phone sound on the PC',
          offDetail: 'Some apps, like films, do not allow it',
          on: 'Phone sound plays on the PC',
        ),
        const YfSection('What the computer may do'),
        YfCard.rows([
          _Access(
            icon: Ph.handTap,
            title: 'Touch and type here',
            detail: 'Only while it sees the screen',
            on: _touch,
            onTap: () => _open('touch'),
          ),
          _Access(
            icon: Ph.bell,
            title: 'Read and answer notifications',
            detail: 'Also who is calling',
            on: _notes,
            onTap: () => _open('notes'),
          ),
        ]),
        Text(
          'Greyed out in the settings? Open the page of yfph there, tap the three dots, then “Allow '
          'restricted settings”. Android does this for apps that are not from its store.',
          style: YfType.caption.copyWith(color: p.inkSoft),
        ),
        if (_notes == true) ...[
          const YfSection('Notifications on the PC'),
          if (apps.isEmpty)
            YfCard(
              child: Text(
                'Apps show up here once they have a notification.',
                style: YfType.body.copyWith(color: p.inkSoft),
              ),
            )
          else
            YfCard.rows([
              for (final e in apps.entries)
                YfSwitchRow(
                  icon: Ph.appWindow,
                  title: e.value.$1,
                  value: !off.containsKey(e.key),
                  onChanged: (on) => _allow(e.key, e.value.$1, on),
                ),
            ]),
        ],
      ],
    );
  }
}

class _Access extends StatelessWidget {
  const _Access({
    required this.icon,
    required this.title,
    required this.detail,
    required this.on,
    required this.onTap,
  });

  final IconData icon;
  final String title;
  final String detail;
  final bool? on;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) => YfRow(
    icon: icon,
    title: title,
    detail: detail,
    trailing: on == null
        ? null
        : InlineButton(label: on! ? 'Allowed' : 'Allow', primary: !on!, onTap: onTap),
  );
}

class _Share extends ConsumerWidget {
  const _Share({
    required this.role,
    required this.icon,
    required this.off,
    required this.offDetail,
    required this.on,
  });

  final RoleId role;
  final IconData icon;
  final String off;
  final String offDetail;
  final String on;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final now = ref.myRole(role);
    final live = const {RoleRun.on, RoleRun.starting, RoleRun.paused}.contains(now.run);
    if (now.problem != null && !live) {
      return FailureCard(
        failure: now.problem!,
        onFix: () => unawaited(ref.startRole(context, role)),
      );
    }
    return YfCard(
      active: live,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          YfRow(icon: icon, title: live ? on : off, detail: live ? null : offDetail),
          if (live)
            YfQuietButton(label: 'Stop', icon: Ph.stop, onTap: () => ref.stopRole(role))
          else
            YfQuietButton(
              label: 'Start',
              icon: Ph.play,
              onTap: () => unawaited(ref.startRole(context, role)),
            ),
        ],
      ),
    );
  }
}
