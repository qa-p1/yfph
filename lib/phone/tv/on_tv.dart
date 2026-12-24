import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/phone/dictate/speech_models.dart';
import 'package:yfph/ui/parts.dart';
import 'package:yfph/ui/screen_parts.dart';

/// Writes in the field that is open on the TV.
Future<void> typeOnTv(BuildContext context, CoreApi core) =>
    showYfSheet<void>(context, builder: (_) => _TypeSheet(core: core));

class _TypeSheet extends StatefulWidget {
  const _TypeSheet({required this.core});

  final CoreApi core;

  @override
  State<_TypeSheet> createState() => _TypeSheetState();
}

class _TypeSheetState extends State<_TypeSheet> {
  final _text = TextEditingController();
  String? _wrong;

  @override
  void dispose() {
    _text.dispose();
    super.dispose();
  }

  Future<void> _do(String topic, Map<String, Object?> v) async {
    try {
      await widget.core.ask(topic, v);
      if (mounted) setState(() => _wrong = null);
    } on AppFailure catch (f) {
      if (mounted) setState(() => _wrong = f.message);
    }
  }

  Future<void> _send() async {
    final s = _text.text;
    if (s.isEmpty) return;
    await _do('tv.text', {'s': s});
    if (mounted && _wrong == null) _text.clear();
  }

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.m,
      children: [
        Text('Type on the TV', style: YfType.heading.copyWith(color: p.ink)),
        Text(
          'Open the search or a text field on the TV first.',
          style: YfType.body.copyWith(color: p.inkSoft),
        ),
        TextField(
          controller: _text,
          autofocus: true,
          autocorrect: false,
          textInputAction: TextInputAction.send,
          onEditingComplete: () => unawaited(_send()),
          decoration: const InputDecoration(labelText: 'Text for the TV'),
        ),
        if (_wrong != null) Text(_wrong!, style: YfType.body.copyWith(color: p.warn)),
        YfPrimaryButton(
          label: 'Send to the TV',
          icon: Ph.paperPlaneRight,
          onTap: () => unawaited(_send()),
        ),
        Row(
          spacing: YfSpace.s,
          children: [
            Expanded(
              child: YfQuietButton(
                label: 'Erase',
                icon: Ph.backspace,
                onTap: () => unawaited(_do('tv.key', {'k': 'erase'})),
              ),
            ),
            Expanded(
              child: YfQuietButton(
                label: 'Enter',
                icon: Ph.arrowElbowDownLeft,
                onTap: () => unawaited(_do('tv.key', {'k': 'enter'})),
              ),
            ),
          ],
        ),
      ],
    );
  }
}

/// Writes on the TV what is said to the phone, for as long as the sheet is open.
Future<void> speakToTv(BuildContext context, WidgetRef ref) async {
  await ref.startRole(context, RoleId.dictate, {'mode': 'tv', 'sound': 'phone'});
  if (!context.mounted) return;
  await showYfSheet<void>(context, builder: (_) => const _SpeakSheet());
  ref.stopRole(RoleId.dictate);
}

class _SpeakSheet extends ConsumerWidget {
  const _SpeakSheet();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final p = context.yf;
    final v = ref.watch(topicProvider('dictate')) ?? const <String, Object?>{};
    final models = v.maps('models');
    if (models.isNotEmpty && !models.any((m) => m.yes('have'))) return const SpeechSetup();
    final heard = v.str('now', v.maps('lines').lastOrNull?.str('text') ?? '');
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.m,
      children: [
        Text('Speak to the TV', style: YfType.heading.copyWith(color: p.ink)),
        Text(
          'Open the search on the TV, then say what you look for.',
          style: YfType.body.copyWith(color: p.inkSoft),
        ),
        Text(heard, style: YfType.heading.copyWith(color: p.accentText)),
        const LevelBars(role: RoleId.dictate),
        YfPrimaryButton(label: 'Done', icon: Ph.check, onTap: () => Navigator.of(context).pop()),
      ],
    );
  }
}

/// Photos, films or a whole screen on the TV.
class PutOnTv extends ConsumerStatefulWidget {
  const PutOnTv({super.key});

  @override
  ConsumerState<PutOnTv> createState() => _PutOnTvState();
}

class _PutOnTvState extends ConsumerState<PutOnTv> {
  /// What was chosen, to go through it one by one.
  List<BigFile> _all = const [];
  int _at = 0;

  /// How much of it is sent. Null when nothing is on its way.
  double? _sent;

  /// Grows with every new one, so that an older one stops.
  int _turn = 0;

  CoreApi get _core => ref.read(coreProvider);

  @override
  void dispose() {
    _turn++;
    super.dispose();
  }

  Future<void> _pictures() async {
    final got = await pickPictures();
    if (got.isEmpty || !mounted) return;
    _all = got;
    await _show(0);
  }

  Future<void> _show(int at) async {
    final turn = ++_turn;
    bool still() => mounted && turn == _turn;
    setState(() {
      _at = at;
      _sent = 0;
    });
    try {
      final f = _all[at];
      final id = await sendStream(
        _core,
        f.read(),
        f.size,
        goOn: still,
        onDone: (d) {
          if (still()) setState(() => _sent = d);
        },
      );
      await _core.ask('tv.show', {'upload': id, 'name': f.name}, '', const Duration(seconds: 40));
    } on Stopped {
      return;
    } on AppFailure catch (f) {
      if (mounted && still()) say(context, f.message);
    } catch (_) {
      if (mounted && still()) say(context, 'That file could not be read.');
    }
    if (still()) setState(() => _sent = null);
  }

  Future<void> _phone() async {
    final on = await ref.startRole(context, RoleId.phoneScreen);
    if (!on || !mounted) return;
    final ok = await tryIt(
      context,
      () => _core.ask('tv.show', {'screen': 'phone'}, '', const Duration(seconds: 40)),
    );
    if (!ok) ref.stopRole(RoleId.phoneScreen);
  }

  Future<void> _computer() async {
    final s = await pickSource(context, title: 'Show on the TV');
    if (s == null || !mounted) return;
    await tryIt(
      context,
      () => _core.ask('tv.show', {'screen': 'pc', 'source': s}, '', const Duration(seconds: 40)),
    );
  }

  Future<void> _stop(Map<String, Object?>? shown) async {
    _turn++;
    setState(() {
      _sent = null;
      _all = const [];
    });
    if (_core.now.roles[_core.now.me.id]?[RoleId.phoneScreen]?.run == RoleRun.on) {
      ref.stopRole(RoleId.phoneScreen);
    }
    if (shown != null) await tryIt(context, () => _core.ask('tv.stop'));
  }

  void _choose() {
    final android = ref.read(coreProvider).now.me.kind == DeviceKind.android;
    unawaited(
      showYfSheet<void>(
        context,
        builder: (context) {
          void go(Future<void> Function() what) {
            Navigator.of(context).pop();
            unawaited(what());
          }

          return Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            spacing: YfSpace.s,
            children: [
              Text('Put on the TV', style: YfType.heading.copyWith(color: context.yf.ink)),
              YfRow(
                icon: Ph.images,
                title: 'Photos and videos',
                detail: 'Go through several with the arrows',
                onTap: () => go(_pictures),
              ),
              YfRow(
                icon: Ph.deviceMobile,
                title: 'The screen of this phone',
                detail: android
                    ? 'The phone asks you before it starts'
                    : 'An iPhone or iPad does not let other apps send it. Photos and videos work.',
                onTap: android ? () => go(_phone) : null,
              ),
              YfRow(
                icon: Ph.monitor,
                title: 'The screen of ${ref.pcNow?.name ?? 'the computer'}',
                detail: 'With its sound, one or two seconds late',
                onTap: () => go(_computer),
              ),
            ],
          );
        },
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final shown = ref.watch(topicProvider('tv'))?.inner('showing');
    if (_sent == null && shown == null) {
      return YfCard.rows([
        YfRow(
          icon: Ph.screencast,
          title: 'Put my phone on the TV',
          detail: 'Photos, videos or the whole screen',
          onTap: _choose,
        ),
      ]);
    }
    final many = _all.length > 1;
    return YfCard(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          Text(
            _sent != null ? 'Sending ${_all[_at].name}' : 'On the TV: ${shown!.str('title')}',
            maxLines: 2,
            overflow: TextOverflow.ellipsis,
            style: YfType.strong.copyWith(color: p.ink),
          ),
          if (_sent != null) LinearProgressIndicator(value: _sent == 1 ? null : _sent),
          Row(
            spacing: YfSpace.s,
            children: [
              if (many) ...[
                YfIconButton(
                  icon: Ph.caretLeft,
                  label: 'The photo before',
                  onTap: _at == 0 ? null : () => unawaited(_show(_at - 1)),
                ),
                Text(
                  '${_at + 1} of ${_all.length}',
                  style: YfType.caption.copyWith(color: p.inkSoft),
                ),
                YfIconButton(
                  icon: Ph.caretRight,
                  label: 'The next photo',
                  onTap: _at + 1 == _all.length ? null : () => unawaited(_show(_at + 1)),
                ),
              ],
              Expanded(
                child: YfQuietButton(
                  label: _sent != null ? 'Cancel' : 'Take it off',
                  onTap: () => unawaited(_stop(shown)),
                ),
              ),
            ],
          ),
          if (_sent == null)
            YfQuietButton(label: 'Something else', icon: Ph.screencast, onTap: _choose),
        ],
      ),
    );
  }
}
