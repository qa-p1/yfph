import 'dart:async';

import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/ui/ask_keys.dart';
import 'package:yfph/ui/parts.dart';

/// The pages of the soundboard.
const soundPages = ['Stream', 'Meme', 'Music', 'Mine'];

/// Asks for a sound file and puts it on the page "Mine". [progress] hears how much is sent, and
/// null at the end.
Future<bool> addSound(BuildContext context, CoreApi core, ValueChanged<double?> progress) async {
  final file = await pickFile(kinds: const ['mp3', 'wav', 'ogg', 'm4a', 'aac', 'flac']);
  if (file == null || !context.mounted) return false;
  progress(0);
  final name = file.name.replaceFirst(RegExp(r'\.[^.]*$'), '');
  final ok = await tryIt(context, () async {
    final id = await sendFile(core, file.bytes, onDone: progress);
    await core.ask(
      'sounds.put',
      {
        'upload': id,
        'name': file.name,
        'pad': {
          'id': 'mine_${DateTime.now().millisecondsSinceEpoch}',
          'label': name.length > 18 ? name.substring(0, 18).trim() : name,
          'icon': 'musicNote',
          'page': 'Mine',
          'tone': YfSwatch.values[DateTime.now().second % YfSwatch.values.length].name,
        },
      },
      '',
      const Duration(seconds: 40),
    );
  });
  progress(null);
  return ok;
}

Future<void> editSound(BuildContext context, CoreApi core, Map<String, Object?> pad) =>
    showYfSheet<void>(
      context,
      builder: (_) => EditPad(pad: pad, core: core),
    );

/// Changes the name, colour, volume and keys of one sound. Also used on the computer.
class EditPad extends StatefulWidget {
  const EditPad({super.key, required this.pad, required this.core});

  final Map<String, Object?> pad;
  final CoreApi core;

  @override
  State<EditPad> createState() => _EditPadState();
}

class _EditPadState extends State<EditPad> {
  late var _pad = Map.of(widget.pad);
  late final _name = TextEditingController(text: widget.pad.str('label'));

  DeviceKind? get _computer {
    final s = widget.core.now;
    return s.me.kind.isComputer
        ? s.me.kind
        : s.devices.where((d) => d.kind.isComputer && d.active).firstOrNull?.kind;
  }

  bool get _own => widget.pad['file'] != null;

  @override
  void dispose() {
    _name.dispose();
    super.dispose();
  }

  List<int> get _keys => codesOf(_pad.str('keys'));

  Future<void> _askKeys() async {
    final got = await askKeys(
      context,
      title: 'Keys on the computer',
      label: _pad.str('label'),
      codes: _keys,
      kind: _computer,
      canRemove: _keys.isNotEmpty,
    );
    if (got != null && mounted) _set('keys', got.codes.join(','));
  }

  void _set(String k, Object? v) => setState(() => _pad = {..._pad, k: v});

  Future<void> _done(String topic, Map<String, Object?> v) async {
    if (await tryIt(context, () => widget.core.ask(topic, v)) && mounted) {
      Navigator.of(context).pop();
    }
  }

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.l,
      children: [
        Text('Change sound', style: YfType.heading.copyWith(color: p.ink)),
        TextField(
          controller: _name,
          maxLength: 18,
          decoration: const InputDecoration(labelText: 'Name', counterText: ''),
          onTapOutside: (_) => FocusScope.of(context).unfocus(),
        ),
        SwatchPicker(value: _pad.str('tone'), onChanged: (c) => _set('tone', c)),
        LiveSlider(
          label: 'Volume',
          icon: Ph.speakerHigh,
          max: 200,
          value: _pad.num0('volume', 1) * 100,
          onChanged: (v) => _set('volume', v / 100),
        ),
        YfSwitchRow(
          icon: Ph.repeat,
          title: 'Play again and again',
          value: _pad.yes('loop'),
          onChanged: (v) => _set('loop', v),
        ),
        YfRow(
          icon: Ph.keyboard,
          title: 'Keys on the computer',
          detail: _keys.isEmpty ? 'None' : keysText(_keys, kind: _computer),
          trailing: InlineButton(label: 'Change', onTap: () => unawaited(_askKeys())),
        ),
        YfPrimaryButton(
          label: 'Save',
          onTap: () => unawaited(
            _done('sounds.put', {
              'pad': {..._pad, if (_name.text.trim().isNotEmpty) 'label': _name.text.trim()},
            }),
          ),
        ),
        YfQuietButton(
          icon: Ph.trash,
          label: _own ? 'Delete this sound' : 'Take it off the board',
          danger: true,
          onTap: () => unawaited(_done('sounds.drop', {'id': _pad['id']})),
        ),
      ],
    );
  }
}
