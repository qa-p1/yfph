import 'dart:async';
import 'dart:io';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:path_provider/path_provider.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/phone_system.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/ui/parts.dart';

/// `01:52, 14 seconds`, or with the day when it is not from tonight.
String clipTime(DateTime at, int secs, DateTime now) {
  String two(int n) => '$n'.padLeft(2, '0');
  final clock = '${two(at.hour)}:${two(at.minute)}';
  final day = now.difference(at) < const Duration(hours: 18)
      ? ''
      : '${const ['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday', 'Sunday'][at.weekday - 1]} '
            '${at.day}.${at.month}., ';
  return '$day$clock, $secs ${secs == 1 ? 'second' : 'seconds'}';
}

/// One film of what happened. A tap brings it from the computer and plays it.
class ClipRow extends ConsumerStatefulWidget {
  const ClipRow({super.key, required this.clip, this.onRemove});

  final Map<String, Object?> clip;
  final VoidCallback? onRemove;

  @override
  ConsumerState<ClipRow> createState() => _ClipRowState();
}

class _ClipRowState extends ConsumerState<ClipRow> {
  bool _busy = false;

  Future<void> _play() async {
    if (_busy) return;
    setState(() => _busy = true);
    await tryIt(context, () async {
      final core = ref.read(coreProvider);
      final id = widget.clip.str('id');
      final dir = Directory('${(await getTemporaryDirectory()).path}/yfph_films');
      final file = File('${dir.path}/$id.mp4');
      if (!file.existsSync()) {
        final parts = FileParts();
        final whole = core
            .told('watch.film')
            .where((e) => e.v['id'] == id)
            .map((e) => parts.add(e.v))
            .firstWhere((b) => b != null)
            .timeout(
              const Duration(minutes: 2),
              onTimeout: () => throw AppFailure.fromCode(FailureCode.linkLost),
            );
        whole.ignore();
        await core.ask('watch.clip', {'id': id}, '', const Duration(seconds: 30));
        final bytes = await whole;
        // Only the last few stay on the phone.
        if (dir.existsSync()) await dir.delete(recursive: true);
        await dir.create(recursive: true);
        await file.writeAsBytes(bytes!);
      }
      await PhoneSystem.instance.call<void>('film', file.path);
    });
    if (mounted) setState(() => _busy = false);
  }

  @override
  Widget build(BuildContext context) {
    final c = widget.clip;
    final at = DateTime.fromMillisecondsSinceEpoch(c.num0('at').toInt());
    return YfRow(
      icon: c.str('kind') == 'sound' ? Ph.waveform : Ph.filmStrip,
      title: c.str('what'),
      detail: clipTime(at, c.num0('secs').toInt(), DateTime.now()),
      onTap: _play,
      trailing: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          if (widget.onRemove != null)
            YfIconButton(icon: Ph.trash, label: 'Delete ${c.str('what')}', onTap: widget.onRemove),
          if (_busy)
            const SizedBox.square(
              dimension: YfSize.minTap,
              child: Center(
                child: SizedBox.square(
                  dimension: 18,
                  child: CircularProgressIndicator(strokeWidth: 2.4),
                ),
              ),
            )
          else
            YfIconButton(icon: PhFill.play, label: 'Play ${c.str('what')}', onTap: _play),
        ],
      ),
    );
  }
}

/// Every film that the computer keeps.
Future<void> showClips(BuildContext context) =>
    showYfSheet<void>(context, builder: (context) => const _AllClips());

class _AllClips extends ConsumerWidget {
  const _AllClips();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final p = context.yf;
    final clips = ref.watch(topicProvider('watch'))?.maps('clips') ?? const [];
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.m,
      children: [
        Text('What happened', style: YfType.heading.copyWith(color: p.ink)),
        Text(
          'Films stay on your computer, 5 GB at most. The oldest go first.',
          style: YfType.body.copyWith(color: p.inkSoft),
        ),
        if (clips.isEmpty)
          Text('Nothing yet.', style: YfType.body.copyWith(color: p.inkSoft))
        else
          YfCard.rows([
            for (final c in clips)
              ClipRow(
                key: ValueKey(c['id']),
                clip: c,
                onRemove: () => unawaited(
                  tryIt(
                    context,
                    () => ref.read(coreProvider).ask('watch.remove', {'id': c.str('id')}),
                  ),
                ),
              ),
          ]),
      ],
    );
  }
}
