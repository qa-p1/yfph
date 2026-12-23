import 'dart:async';
import 'dart:ui' show PlatformDispatcher;

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/languages.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/phone_system.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/media/phone_media.dart';
import 'package:yfph/phone/access/switches_screen.dart';
import 'package:yfph/phone/camera/camera_picture.dart';
import 'package:yfph/phone/dictate/speech_models.dart';
import 'package:yfph/ui/parts.dart';
import 'package:yfph/ui/screen_parts.dart';

/// A computer for people who cannot use a mouse and keyboard well (`Access.png`).
class AccessScreen extends ConsumerStatefulWidget {
  const AccessScreen({super.key});

  @override
  ConsumerState<AccessScreen> createState() => _AccessScreenState();
}

class _AccessScreenState extends ConsumerState<AccessScreen> with SettingsActions<AccessScreen> {
  static const _senses = ['head', 'eyes', 'voice'];
  Timer? _scroll;

  @override
  void dispose() {
    _scroll?.cancel();
    super.dispose();
  }

  bool _isOn(RoleStatus r) => const {RoleRun.on, RoleRun.starting, RoleRun.paused}.contains(r.run);

  /// Head, eyes and voice belong to one role: the first one starts it, the last one ends it.
  void _sense(String what, bool on) {
    final me = _core.now.me.id;
    final now = _core.now.roles[me]?[RoleId.access] ?? const RoleStatus(run: RoleRun.off);
    final live = _isOn(now);
    final next = {for (final s in _senses) s: live && now.settings[s] == true, what: on};
    if (!next.containsValue(true)) {
      ref.stopRole(RoleId.access);
    } else if (live) {
      ref.setRole(RoleId.access, {what: on, if (what == 'voice') 'lang': _language});
    } else {
      unawaited(ref.startRole(context, RoleId.access, {...next, 'lang': _language}));
    }
  }

  late final CoreApi _core = ref.read(coreProvider);

  /// Orders are short, so the language of the phone is a better guess than what they sound like.
  String get _language {
    final chosen = ref.roleNow(RoleId.access)['lang'];
    if (chosen is String && chosen.isNotEmpty) return chosen;
    final code = PlatformDispatcher.instance.locale.languageCode;
    return languageNames.containsKey(code) ? code : 'auto';
  }

  void _click() => _core
    ..input(const ButtonInput(MouseButton.left, down: true))
    ..input(const ButtonInput(MouseButton.left, down: false));

  void _down([Object? _]) => _core.input(const ScrollInput(0, -60));

  Future<void> _call({bool change = false}) async {
    final number = ref.keptNow('family', '');
    if (number.isEmpty || change) {
      final got = await askText(
        context,
        title: 'Who should this button call?',
        yes: 'Keep',
        start: number,
        hint: 'A phone number',
        keyboard: TextInputType.phone,
      );
      if (got != null) ref.keep('family', got.trim());
      return;
    }
    final ok = await PhoneSystem.instance.call<bool>('dial', number);
    if (ok == false && mounted) say(context, 'This device cannot make calls.');
  }

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final pc = ref.watch(reachableProvider);
    final role = ref.myRole(RoleId.access);
    final set = ref.roleSettings(RoleId.access);
    final live = _isOn(role);
    bool on(String what) => live && role.settings[what] == true;
    final (head, eyes, voice) = (on('head'), on('eyes'), on('voice'));
    final v = ref.watch(topicProvider('access')) ?? const <String, Object?>{};
    final models = v.maps('models');
    final hand = ref.kept('one_hand', '');
    final hold = set.num0('hold', 800);
    final family = ref.kept('family', '');

    return YfPage(
      title: 'Easy control',
      children: [
        Text('Use a computer your way.', style: YfType.headline.copyWith(color: p.ink)),
        if (pc == null)
          const YfEmpty(
            icon: Ph.monitor,
            title: 'No computer is connected',
            detail: 'Connect one, and use it with your head, your voice or one big button.',
          ),
        if (role.run == RoleRun.failed && role.problem != null) FailureCard(failure: role.problem!),
        YfCard.rows([
          YfSwitchRow(
            icon: Ph.smiley,
            title: 'Move with my head',
            detail: 'Turn to move, raise a brow to click',
            value: head,
            onChanged: pc == null ? null : (on) => _sense('head', on),
          ),
          YfSwitchRow(
            icon: Ph.eye,
            title: 'Look to scroll',
            detail: eyes ? 'Look at the lower or upper edge for a moment' : null,
            value: eyes,
            onChanged: pc == null ? null : (on) => _sense('eyes', on),
          ),
          YfSwitchRow(
            icon: Ph.microphone,
            title: 'Voice control',
            detail: '“Click Send”, “Scroll down”',
            value: voice,
            onChanged: pc == null || !v.yes('can', or: true) ? null : (on) => _sense('voice', on),
          ),
          YfSwitchRow(
            icon: Ph.toggleRight,
            title: 'Switch control',
            detail: 'One or two big buttons, scanning',
            value: set.yes('switch'),
            onChanged: (on) {
              ref.setRole(RoleId.access, {'switch': on});
              if (on) unawaited(context.push('/access/switch'));
            },
          ),
        ]),
        if (head || eyes) _Face(v: v),
        if (voice && models.isNotEmpty && !models.any((m) => m.yes('have')))
          const SpeechSetup()
        else if (voice)
          _Voice(v: v, lang: set.str('lang', 'auto')),
        YfCard.rows([
          LiveSlider(
            label: 'Move speed',
            value: set.num0('speed', .35) * 100,
            min: 5,
            onChanged: (x) => ref.setRole(RoleId.access, {'speed': x.round() / 100}),
          ),
          LiveSlider(
            label: 'Hold to click',
            value: hold,
            max: 2000,
            unit: 'ms',
            onChanged: (x) => ref.setRole(RoleId.access, {
              // Less than this would click all the time. At the very left it is off.
              'hold': x < 200 ? 0 : (x / 50).round() * 50,
            }),
          ),
          YfSwitchRow(
            icon: Ph.handTap,
            title: 'Ignore shaky taps',
            detail: 'In the whole app',
            value: ref.kept('steady', false),
            onChanged: (on) => ref.keep('steady', on),
          ),
        ]),
        const YfSection('Big buttons'),
        _Tiles(
          children: [
            _BigTile(
              label: 'Click',
              icon: Ph.cursorClick,
              color: YfSwatch.cobalt.color,
              ink: YfSwatch.cobalt.on,
              onTap: pc == null ? null : _click,
            ),
            GestureDetector(
              onLongPressStart: pc == null
                  ? null
                  : (_) => _scroll = Timer.periodic(const Duration(milliseconds: 60), _down),
              onLongPressEnd: (_) => _scroll?.cancel(),
              onLongPressCancel: () => _scroll?.cancel(),
              child: _BigTile(
                label: 'Scroll',
                icon: Ph.arrowDown,
                color: YfSwatch.night.color,
                ink: YfSwatch.night.on,
                onTap: pc == null
                    ? null
                    : () {
                        for (var i = 0; i < 4; i++) {
                          _down();
                        }
                      },
              ),
            ),
            _BigTile(
              label: 'Back',
              icon: Ph.arrowLeft,
              color: p.surface,
              ink: p.ink,
              onTap: pc == null
                  ? null
                  : () => _core.input(ComboInput(goBack(mac: ref.pcNow?.kind == DeviceKind.macos))),
            ),
            _BigTile(
              label: 'Call family',
              icon: Ph.phoneCall,
              color: YfSwatch.sun.color,
              ink: YfSwatch.sun.on,
              onTap: () => unawaited(_call()),
              onLongPress: family.isEmpty ? null : () => unawaited(_call(change: true)),
            ),
          ],
        ),
        YfCard.rows([
          YfSwitchRow(
            icon: Ph.hand,
            title: 'One-handed layouts',
            detail: 'Everything within your thumb’s reach',
            value: hand.isNotEmpty,
            onChanged: (on) => ref.keep('one_hand', on ? 'right' : ''),
          ),
          YfRow(
            icon: Ph.textAa,
            title: 'Bigger text and buttons',
            detail: SettingsActions.textSizes[ref.kept('text_size', 'normal')]?.$1,
            onTap: () => unawaited(
              choose(
                'text_size',
                'Text size',
                Ph.textAa,
                SettingsActions.textSizes,
                ref.keptNow('text_size', 'normal'),
              ),
            ),
          ),
        ]),
      ],
    );
  }
}

/// What the camera sees, and where the middle is.
class _Face extends ConsumerWidget {
  const _Face({required this.v});

  final Map<String, Object?> v;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final p = context.yf;
    final why = v.str('no_head');
    final (title, detail) = switch (null) {
      _ when why.isNotEmpty => ('That does not work', why),
      _ when !v.yes('face') => (
        'Looking for your face',
        'Put the phone in front of you, at the height of your eyes.',
      ),
      _ when !v.yes('ready') => ('Look straight ahead', 'This becomes the middle.'),
      _ when v.yes('brow') => ('Click', 'Your brow is up.'),
      _ => ('Your face is seen', 'The mouse rests while you look straight ahead.'),
    };
    return YfCard(
      child: Row(
        spacing: YfSpace.m,
        children: [
          SizedBox.square(
            dimension: 88,
            child: Stack(
              fit: StackFit.expand,
              children: [
                ClipRRect(
                  borderRadius: BorderRadius.circular(YfRadii.quiet),
                  child: ExcludeSemantics(
                    child: CameraPicture(
                      front: true,
                      of: ref.watch(phoneMediaProvider)?.access.camera,
                    ),
                  ),
                ),
                // How long until it clicks by itself.
                if (v.num0('waited') > 0)
                  Center(
                    child: CircularProgressIndicator(
                      value: v.num0('waited').clamp(0, 1),
                      color: p.accent,
                    ),
                  ),
              ],
            ),
          ),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              spacing: YfSpace.xs,
              children: [
                Semantics(
                  liveRegion: true,
                  child: Text(title, style: YfType.strong.copyWith(color: p.ink)),
                ),
                Text(detail, style: YfType.small.copyWith(color: why.isEmpty ? p.inkSoft : p.warn)),
                if (v.yes('ready'))
                  InlineButton(
                    label: 'This is the middle',
                    icon: Ph.crosshair,
                    onTap: () => unawaited(
                      tryIt(context, () => ref.read(coreProvider).ask('access.middle')),
                    ),
                  ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

/// What was understood, what was done, and what else can be said.
class _Voice extends ConsumerWidget {
  const _Voice({required this.v, required this.lang});

  final Map<String, Object?> v;
  final String lang;

  static const _all = [
    ('“Click Send”, “Open Chrome”', 'Any button, link or program by its name'),
    ('“Click”, “Double click”, “Right click”', 'Where the mouse is'),
    ('“Hold”, “Drop”', 'To move something'),
    ('“Scroll down”, “Page up”, “Go to the top”', 'To read'),
    ('“Type see you at eight”', 'Writes it'),
    ('“Go back”, “Enter”, “Copy”, “Paste”, “Undo”, “Save”', 'Keys'),
    ('“Stop listening”', 'Turns voice control off'),
  ];

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final p = context.yf;
    final (why, said, did) = (v.str('no_voice'), v.str('said'), v.str('did'));
    return YfCard(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          Semantics(
            liveRegion: true,
            child: Text(
              why.isNotEmpty
                  ? why
                  : !v.yes('hearing')
                  ? 'Getting ready'
                  : v.yes('speaking')
                  ? 'Hearing you'
                  : said.isEmpty
                  ? 'Say what to do'
                  : '“$said”',
              style: YfType.title.copyWith(color: why.isEmpty ? p.ink : p.warn),
            ),
          ),
          if (said.isNotEmpty && why.isEmpty)
            Text(
              did.isEmpty ? 'That is no order I know.' : did,
              style: YfType.body.copyWith(color: did.isEmpty ? p.inkSoft : p.accentText),
            ),
          Wrap(
            spacing: YfSpace.s,
            runSpacing: YfSpace.s,
            children: [
              InlineButton(
                label: 'What can I say?',
                onTap: () => unawaited(
                  showYfSheet<void>(
                    context,
                    builder: (context) => Column(
                      mainAxisSize: MainAxisSize.min,
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      spacing: YfSpace.m,
                      children: [
                        Text(
                          'What can I say?',
                          style: YfType.heading.copyWith(color: context.yf.ink),
                        ),
                        for (final (say, what) in _all)
                          YfRow(icon: Ph.chatCircle, title: say, detail: what),
                      ],
                    ),
                  ),
                ),
              ),
              InlineButton(
                label: lang == 'auto' ? 'Any language' : languageName(lang),
                icon: Ph.translate,
                onTap: () => unawaited(_language(context, ref)),
              ),
            ],
          ),
        ],
      ),
    );
  }

  /// The ones that orders are known in.
  static const _known = ['auto', 'en', 'de', 'es', 'fr', 'it', 'pt'];

  Future<void> _language(BuildContext context, WidgetRef ref) => showYfSheet<void>(
    context,
    builder: (context) => Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.s,
      children: [
        Text('I give orders in', style: YfType.heading.copyWith(color: context.yf.ink)),
        for (final l in _known)
          YfRow(
            icon: Ph.translate,
            title: l == 'auto' ? 'Any of them' : languageName(l),
            trailing: l == lang
                ? Icon(Ph.check, color: context.yf.accent, semanticLabel: 'Chosen')
                : const SizedBox.shrink(),
            onTap: () {
              ref.setRole(RoleId.access, {'lang': l});
              Navigator.of(context).pop();
            },
          ),
      ],
    ),
  );
}

/// Two next to each other, or one below the other when the text is large.
class _Tiles extends StatelessWidget {
  const _Tiles({required this.children});

  final List<Widget> children;

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, box) {
      final two = box.maxWidth >= MediaQuery.textScalerOf(context).scale(240);
      final w = two ? (box.maxWidth - YfSpace.m) / 2 : box.maxWidth;
      return Wrap(
        spacing: YfSpace.m,
        runSpacing: YfSpace.m,
        children: [for (final c in children) SizedBox(width: w, child: c)],
      );
    },
  );
}

class _BigTile extends StatelessWidget {
  const _BigTile({
    required this.label,
    required this.icon,
    required this.color,
    required this.ink,
    required this.onTap,
    this.onLongPress,
  });

  final String label;
  final IconData icon;
  final Color color;
  final Color ink;
  final VoidCallback? onTap;
  final VoidCallback? onLongPress;

  @override
  Widget build(BuildContext context) => Opacity(
    opacity: onTap == null ? .45 : 1,
    child: YfPress(
      radius: YfRadii.picture,
      color: color,
      haptic: true,
      onTap: onTap,
      onLongPress: onLongPress,
      child: ConstrainedBox(
        constraints: const BoxConstraints(minHeight: 112),
        child: Center(
          child: Padding(
            padding: const EdgeInsets.all(YfSpace.m),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              spacing: YfSpace.s,
              children: [
                Icon(icon, size: 36, color: ink),
                Text(
                  label,
                  textAlign: TextAlign.center,
                  style: YfType.title.copyWith(color: ink),
                ),
              ],
            ),
          ),
        ),
      ),
    ),
  );
}
