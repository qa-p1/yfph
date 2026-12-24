import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/languages.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/phone_system.dart';
import 'package:yfph/phone/dictate/speech_models.dart';
import 'package:yfph/ui/parts.dart';
import 'package:yfph/ui/screen_parts.dart';

/// What is said becomes text on the computer, captions over it, or another language
/// (`Dictate.png`, always dark).
class DictateScreen extends ConsumerStatefulWidget {
  const DictateScreen({super.key});

  @override
  ConsumerState<DictateScreen> createState() => _DictateScreenState();
}

class _DictateScreenState extends ConsumerState<DictateScreen> {
  static const _modes = ['type', 'captions', 'translate'];

  /// The last line that was read aloud.
  int? _spoken;

  Map<String, Object?> get _set => ref.roleSettings(RoleId.dictate);

  String get _mode {
    final m = _set.str('mode');
    return _modes.contains(m) ? m : 'type';
  }

  void _change(Map<String, Object?> v) => ref.setRole(RoleId.dictate, v);

  /// Captions are for what the computer plays, the others for the one who speaks.
  void _to(String mode) => _change({'mode': mode, 'sound': mode == 'captions' ? 'pc' : 'phone'});

  /// Reads new translations aloud, when that is on.
  void _speak(Map<String, Object?>? v) {
    final last = v?.maps('lines').lastOrNull;
    final n = last?.num0('n').round();
    final first = _spoken == null;
    if (n == null) {
      _spoken ??= 0;
      return;
    }
    if (n == _spoken) return;
    _spoken = n;
    final s = ref.roleNow(RoleId.dictate);
    final text = last!.str('also');
    // What stood there before the page was opened is old.
    if (first || text.isEmpty || !s.yes('speak') || s.str('mode') != 'translate') return;
    final to = s.str('to', 'en');
    unawaited(
      PhoneSystem.instance.call<bool>('voice.speak', {'text': text, 'lang': to}).then((ok) {
        if (ok == false && mounted) {
          say(context, 'This phone has no voice for ${languageName(to)}. Add one in its settings.');
        }
      }),
    );
  }

  @override
  Widget build(BuildContext context) {
    ref.listen(topicProvider('dictate'), (_, v) => _speak(v));
    return DarkPage(builder: _page);
  }

  Widget _page(BuildContext context) {
    final p = context.yf;
    final pc = ref.watch(reachableProvider);
    final v = ref.watch(topicProvider('dictate')) ?? const <String, Object?>{};
    final role = ref.myRole(RoleId.dictate);
    final on = const {RoleRun.on, RoleRun.starting, RoleRun.paused}.contains(role.run);
    final mode = _mode;
    final models = v.maps('models');
    final ready = models.isEmpty || models.any((m) => m.yes('have'));
    final secs = v.num0('secs').round();
    final why = v.str('why');
    final can = v.yes('can', or: true);

    return YfPage(
      title: 'Dictate',
      actions: [
        if (role.run == RoleRun.on && ready) const YfLive('Listening'),
        if (ready && models.isNotEmpty)
          YfIconButton(
            icon: Ph.gear,
            label: 'Speech models',
            onTap: () =>
                unawaited(showYfSheet<void>(context, builder: (_) => const SpeechModelsSheet())),
          ),
      ],
      bottom: !can || pc == null || !ready
          ? null
          : YfPrimaryButton(
              icon: on ? Ph.stop : Ph.microphone,
              label: on ? 'Stop listening' : 'Start listening',
              trailing: on && v.yes('on')
                  ? '${secs ~/ 60}:${'${secs % 60}'.padLeft(2, '0')}'
                  : null,
              busy: role.run == RoleRun.starting,
              onTap: on
                  ? () => ref.stopRole(RoleId.dictate)
                  : () => unawaited(
                      ref.startRole(context, RoleId.dictate, {
                        'mode': mode,
                        'sound': _set.str('sound', mode == 'captions' ? 'pc' : 'phone'),
                      }),
                    ),
            ),
      children: [
        YfSegmented<String>(
          values: _modes,
          labels: const ['Type on PC', 'Captions', 'Translate'],
          value: mode,
          onChanged: _to,
        ),
        if (pc == null)
          const YfEmpty(
            icon: Ph.closedCaptioning,
            title: 'Your computer does the listening',
            detail: 'It is not connected right now. Nothing is ever sent anywhere else.',
          )
        else if (!can)
          const YfEmpty(
            icon: Ph.cpu,
            title: 'This computer is too old for it',
            detail: 'Understanding speech needs a processor from about 2015 or later.',
          )
        else if (!ready)
          const SpeechSetup()
        else ...[
          if (role.run == RoleRun.failed && role.problem != null)
            FailureCard(failure: role.problem!),
          _Text(v: v, mode: mode, on: on),
          LevelBars(role: RoleId.dictate, silent: !on),
          if (why.isNotEmpty)
            Text(why, style: YfType.body.copyWith(color: p.warn))
          else if (v.str('did').isNotEmpty)
            Text(v.str('did'), style: YfType.body.copyWith(color: p.accentText)),
          for (final m in v.strings('missing')) MissingPair(id: m),
          switch (mode) {
            'captions' => _Captions(set: _set, onChanged: _change),
            'translate' => _Translate(set: _set, ways: v.maps('ways'), onChanged: _change),
            _ => _Typing(v: v),
          },
          if (mode == 'type') const _Commands(),
        ],
      ],
    );
  }
}

/// What was heard, large. What may still change is paler.
class _Text extends StatefulWidget {
  const _Text({required this.v, required this.mode, required this.on});

  final Map<String, Object?> v;
  final String mode;
  final bool on;

  @override
  State<_Text> createState() => _TextState();
}

class _TextState extends State<_Text> {
  final _scroll = ScrollController();

  @override
  void didUpdateWidget(_Text old) {
    super.didUpdateWidget(old);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (_scroll.hasClients) {
        unawaited(
          _scroll.animateTo(
            _scroll.position.maxScrollExtent,
            duration: const Duration(milliseconds: 180),
            curve: Curves.easeOut,
          ),
        );
      }
    });
  }

  @override
  void dispose() {
    _scroll.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final lines = widget.v.maps('lines');
    final now = widget.v.str('now');
    final empty = lines.isEmpty && now.isEmpty;
    final hint = switch (widget.mode) {
      'captions' => 'Play a video or join a call. Its words appear here and over the screen.',
      'translate' => 'Speak, and it appears here in the other language.',
      _ => 'Click where the text should go on the computer, then speak.',
    };
    return YfCard(
      child: SizedBox(
        height: (MediaQuery.sizeOf(context).height * .3).clamp(180, 460),
        child: Center(
          child: empty
              ? Text(
                  widget.on && widget.v.yes('speaking') ? 'Hearing you' : hint,
                  textAlign: TextAlign.center,
                  style: YfType.body.copyWith(color: p.inkSoft),
                )
              : SelectionArea(
                  child: ListView(
                    controller: _scroll,
                    shrinkWrap: true,
                    children: [
                      for (final l in lines)
                        Padding(
                          padding: const EdgeInsets.only(bottom: YfSpace.m),
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.stretch,
                            children: [
                              if (l.str('also').isNotEmpty)
                                Text(l.str('text'), style: YfType.body.copyWith(color: p.inkSoft)),
                              Text(
                                l.str('also', l.str('text')),
                                style: YfType.headline.copyWith(color: p.ink),
                              ),
                            ],
                          ),
                        ),
                      if (now.isNotEmpty)
                        Text(now, style: YfType.headline.copyWith(color: p.inkSoft)),
                    ],
                  ),
                ),
        ),
      ),
    );
  }
}

class _Typing extends ConsumerWidget {
  const _Typing({required this.v});

  final Map<String, Object?> v;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final app = v.str('app');
    return YfCard.rows([
      YfRow(
        icon: Ph.cursorText,
        title: 'Typing into',
        detail: app.isEmpty ? ref.pcName : '$app on ${ref.pcName}',
        trailing: switch (v['field']) {
          true => const YfPill('Cursor found', accent: true),
          false => const YfPill('No text field'),
          _ => const SizedBox.shrink(),
        },
      ),
      const YfRow(
        icon: Ph.cloudSlash,
        title: 'Stays on your devices',
        detail: 'Nothing is sent anywhere',
        trailing: SizedBox.shrink(),
      ),
    ]);
  }
}

class _Commands extends StatelessWidget {
  const _Commands();

  @override
  Widget build(BuildContext context) => YfCard(
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.m,
      children: [
        Text('Say it, it happens', style: YfType.strong.copyWith(color: context.yf.ink)),
        const Wrap(
          spacing: YfSpace.s,
          runSpacing: YfSpace.s,
          children: [
            YfPill('“New line”'),
            YfPill('“Delete that”'),
            YfPill('“Open Chrome”'),
            YfPill('“Mute me”'),
            YfPill('“Stop listening”'),
          ],
        ),
      ],
    ),
  );
}

class _Source extends StatelessWidget {
  const _Source({required this.value, required this.onChanged});

  final String value;
  final ValueChanged<Map<String, Object?>> onChanged;

  @override
  Widget build(BuildContext context) => YfSegmented<String>(
    values: const ['pc', 'phone'],
    labels: const ['What the PC plays', 'This phone'],
    value: value,
    onChanged: (s) => onChanged({'sound': s}),
  );
}

class _Captions extends StatelessWidget {
  const _Captions({required this.set, required this.onChanged});

  final Map<String, Object?> set;
  final ValueChanged<Map<String, Object?>> onChanged;

  @override
  Widget build(BuildContext context) => YfCard(
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.m,
      children: [
        _Source(value: set.str('sound', 'pc'), onChanged: onChanged),
        YfSwitchRow(
          icon: Ph.closedCaptioning,
          title: 'Show them on the PC',
          detail: 'Over any call or video',
          value: set.yes('over', or: true),
          onChanged: (on) => onChanged({'over': on}),
        ),
        LanguageRow(
          title: 'Spoken language',
          value: set.str('from', 'auto'),
          auto: true,
          codes: languageNames.keys.toList(),
          onChanged: (l) => onChanged({'from': l}),
        ),
      ],
    ),
  );
}

class _Translate extends StatelessWidget {
  const _Translate({required this.set, required this.ways, required this.onChanged});

  final Map<String, Object?> set;
  final List<Map<String, Object?>> ways;
  final ValueChanged<Map<String, Object?>> onChanged;

  @override
  Widget build(BuildContext context) {
    final to = {'en', for (final w in ways) ...w.strings('to')}.toList();
    return YfCard(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          _Source(value: set.str('sound', 'phone'), onChanged: onChanged),
          LanguageRow(
            title: 'From',
            value: set.str('from', 'auto'),
            auto: true,
            codes: languageNames.keys.toList(),
            onChanged: (l) => onChanged({'from': l}),
          ),
          LanguageRow(
            title: 'Into',
            value: set.str('to', 'en'),
            codes: to,
            onChanged: (l) => onChanged({'to': l}),
          ),
          YfSwitchRow(
            icon: Ph.speakerHigh,
            title: 'Say it out loud',
            detail: 'With the voice of this phone',
            value: set.yes('speak'),
            onChanged: (on) => onChanged({'speak': on}),
          ),
          YfSwitchRow(
            icon: Ph.closedCaptioning,
            title: 'Show it on the PC',
            detail: 'Over any call or video',
            value: set.yes('over', or: true),
            onChanged: (on) => onChanged({'over': on}),
          ),
        ],
      ),
    );
  }
}

/// A language, chosen from a list.
class LanguageRow extends StatelessWidget {
  const LanguageRow({
    super.key,
    required this.title,
    required this.value,
    required this.codes,
    required this.onChanged,
    this.auto = false,
  });

  final String title;
  final String value;
  final List<String> codes;
  final bool auto;
  final ValueChanged<String> onChanged;

  String _name(String c) => c == 'auto' ? 'Found by itself' : languageName(c);

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final all = [...codes]..sort((a, b) => languageName(a).compareTo(languageName(b)));
    return YfRow(
      icon: Ph.translate,
      title: title,
      detail: _name(value),
      onTap: () => unawaited(
        showYfSheet<void>(
          context,
          builder: (context) => Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            spacing: YfSpace.xs,
            children: [
              Text(title, style: YfType.heading.copyWith(color: context.yf.ink)),
              for (final c in [if (auto) 'auto', ...all])
                YfRow(
                  icon: Ph.translate,
                  title: _name(c),
                  trailing: c == value
                      ? Icon(Ph.check, color: p.accentText, semanticLabel: 'Chosen')
                      : const SizedBox.shrink(),
                  onTap: () {
                    Navigator.of(context).pop();
                    onChanged(c);
                  },
                ),
            ],
          ),
        ),
      ),
    );
  }
}
