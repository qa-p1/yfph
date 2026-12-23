import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/media/pages.dart';
import 'package:yfph/ui/parts.dart';

/// The pages scanned so far. They stay until they are sent, also when the page is left.
final scannedProvider = NotifierProvider<Scanned, List<ScanPage>>(Scanned.new);

class Scanned extends Notifier<List<ScanPage>> {
  @override
  List<ScanPage> build() => const [];

  void add(ScanPage p) => state = [...state, p];
  void clear() => state = const [];
  void remove(int i) => state = [...state]..removeAt(i);
  void replace(int i, ScanPage p) => state = [...state]..[i] = p;

  /// One place to the front.
  void up(int i) {
    if (i < 1) return;
    final all = [...state];
    all.insert(i - 1, all.removeAt(i));
    state = all;
  }
}

Future<void> showPages(BuildContext context) =>
    showYfSheet<void>(context, builder: (context) => const _Pages());

class _Pages extends ConsumerWidget {
  const _Pages();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final pages = ref.watch(scannedProvider);
    final all = ref.read(scannedProvider.notifier);
    final p = context.yf;
    if (pages.isEmpty) {
      return Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          Text('No pages yet', style: YfType.title.copyWith(color: p.ink)),
          Text('Scan one and it shows up here.', style: YfType.body.copyWith(color: p.inkSoft)),
        ],
      );
    }
    Future<void> remake(int i) async {
      final old = pages[i];
      final made = await ref
          .read(pageToolsProvider)
          .make(old.photo, old.corners, white: !old.white);
      if (i < ref.read(scannedProvider).length) all.replace(i, made);
    }

    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.m,
      children: [
        Text('Your pages', style: YfType.title.copyWith(color: p.ink)),
        for (final (i, page) in pages.indexed)
          Row(
            spacing: YfSpace.m,
            children: [
              ClipRRect(
                borderRadius: BorderRadius.circular(YfRadii.pill),
                child: Image.memory(
                  page.jpg,
                  width: 54,
                  height: 72,
                  cacheWidth: 162,
                  fit: BoxFit.cover,
                  semanticLabel: 'Page ${i + 1}',
                ),
              ),
              Expanded(
                child: Text('Page ${i + 1}', style: YfType.strong.copyWith(color: p.ink)),
              ),
              if (i > 0)
                YfIconButton(
                  icon: Ph.arrowUp,
                  label: 'Move page ${i + 1} up',
                  onTap: () => all.up(i),
                ),
              YfIconButton(
                icon: page.white ? Ph.palette : Ph.sun,
                label: page.white ? 'Keep the colours of page ${i + 1}' : 'White paper',
                onTap: () => unawaited(tryIt(context, () => remake(i))),
              ),
              YfIconButton(
                icon: Ph.trash,
                label: 'Remove page ${i + 1}',
                onTap: () => all.remove(i),
              ),
            ],
          ),
        YfQuietButton(
          label: 'Keep on this phone',
          icon: Ph.export,
          onTap: () => unawaited(
            tryIt(context, () async {
              final pdf = await ref.read(pageToolsProvider).pdf(pages);
              if (context.mounted) {
                await saveBytes(context, 'Scan.pdf', pdf, mime: 'application/pdf');
              }
            }),
          ),
        ),
      ],
    );
  }
}
