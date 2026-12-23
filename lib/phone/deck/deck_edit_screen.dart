import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/deck_change.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/ui/deck_look.dart';
import 'package:yfph/ui/parts.dart';
import 'package:yfph/ui/steps.dart';

/// Look and steps of one button (`DeckEdit.png`, always dark).
class DeckEditScreen extends ConsumerStatefulWidget {
  const DeckEditScreen({super.key, required this.buttonId, this.page, this.folder});

  /// `new` for one that is not there yet.
  final String buttonId;

  /// Where a new one goes.
  final String? page;
  final String? folder;

  @override
  ConsumerState<DeckEditScreen> createState() => _DeckEditScreenState();
}

class _DeckEditScreenState extends ConsumerState<DeckEditScreen> {
  late DeckButton _b;
  late final DeckButton? _was;
  bool _hold = false;

  @override
  void initState() {
    super.initState();
    _was = ref.read(coreProvider).now.deck.button(widget.buttonId);
    _b =
        _was ??
        DeckButton(
          id: 'b${DateTime.now().millisecondsSinceEpoch}',
          label: 'New button',
          icon: 'sparkle',
          color: 'cobalt',
        );
    _hold = _b.hold.isNotEmpty;
  }

  void _set(DeckButton b) => setState(() => _b = b);

  /// The first step gives a new button its name and icon.
  void _steps(List<DeckStep> tap) {
    var b = _b.copyWith(tap: tap);
    if (_was == null && _b.label == 'New button' && tap.length == 1) {
      final s = tap.single;
      final name = switch (s.kind) {
        'app' || 'sound' => s.args.str('name'),
        'keys' => 'Keys',
        _ => stepText(s),
      };
      b = b.copyWith(
        label: name.length > 24 ? name.substring(0, 24).trim() : name,
        icon: nameOfIcon(stepIcon(s)),
      );
    }
    _set(b.copyWith(slider: b.slider && tap.any((s) => s.kind == 'volume')));
  }

  Future<void> _save() async {
    final core = ref.read(coreProvider);
    final deck = core.now.deck;
    final page = widget.page ?? deck.pages.firstOrNull?.id;
    final folder = (widget.folder ?? '').isEmpty ? null : widget.folder;
    final next = page == null
        ? deck.putPage(DeckPage(id: 'p1', name: 'Main', buttons: [_b]))
        : deck.put(_b, page: page, folder: folder);
    if (await tryIt(context, () => core.run(SaveDeck(next))) && mounted) {
      unawaited(Navigator.of(context).maybePop());
    }
  }

  Future<void> _delete() async {
    final yes = await ask(
      context,
      title: 'Delete ${_b.label}?',
      detail: _b.folder == null
          ? 'The button goes away from the deck.'
          : 'The ${_b.folder!.length} buttons in it go too.',
      yes: 'Delete',
      danger: true,
    );
    if (!yes || !mounted) return;
    final core = ref.read(coreProvider);
    if (await tryIt(context, () => core.run(SaveDeck(core.now.deck.remove(_b.id)))) && mounted) {
      unawaited(Navigator.of(context).maybePop());
    }
  }

  Future<void> _out() async {
    final core = ref.read(coreProvider);
    if (await tryIt(context, () => core.run(SaveDeck(core.now.deck.out(_b.id)))) && mounted) {
      unawaited(Navigator.of(context).maybePop());
    }
  }

  @override
  Widget build(BuildContext context) {
    final deck = ref.live.deck;
    final inFolder =
        _was != null &&
        deck.pages.any((p) => p.buttons.any((b) => b.folder?.any((c) => c.id == _b.id) ?? false));
    return DarkPage(
      builder: (context) {
        final p = context.yf;
        final folder = _b.folder != null;
        return YfPage(
          title: folder ? 'Folder' : 'Button',
          actions: [
            if (_was != null)
              YfIconButton(
                icon: Ph.trash,
                label: 'Delete button',
                onTap: () => unawaited(_delete()),
              ),
          ],
          bottom: YfPrimaryButton(label: 'Save button', onTap: () => unawaited(_save())),
          children: [
            Center(
              child: SizedBox.square(dimension: 124, child: DeckTile(button: _b)),
            ),
            FaceCard(face: _b.face, onChanged: (f) => _set(_b.withFace(f))),
            if (!folder) ...[
              const YfSection('When tapped', note: 'In order'),
              YfCard(
                child: StepList(steps: _b.tap, onChanged: _steps),
              ),
              if (_hold) ...[
                const YfSection('On long press'),
                YfCard(
                  child: StepList(
                    steps: _b.hold,
                    onChanged: (l) => _set(_b.copyWith(hold: l)),
                  ),
                ),
              ],
              if (_b.alt case final alt?)
                FaceCard(
                  title: 'While it is on',
                  face: alt,
                  onChanged: (f) => _set(_b.copyWith(alt: f)),
                ),
              PairRow([
                YfQuietButton(
                  label: _hold ? 'No long press' : 'On long press',
                  icon: Ph.handTap,
                  onPage: true,
                  onTap: () => setState(() {
                    _hold = !_hold;
                    if (!_hold) _b = _b.copyWith(hold: const []);
                  }),
                ),
                YfQuietButton(
                  label: _b.alt == null ? 'Second state' : 'One state',
                  icon: Ph.toggleLeft,
                  onPage: true,
                  onTap: _b.alt == null && !knowsItsState(_b)
                      ? null
                      : () => _set(
                          _b.alt == null
                              ? _b.copyWith(
                                  alt: DeckFace(
                                    label: _b.label,
                                    icon: _b.icon,
                                    color: _b.color == 'brick' ? 'cobalt' : 'brick',
                                  ),
                                )
                              : _b.copyWith(clearAlt: true),
                        ),
                ),
              ]),
              if (_b.tap.any((s) => s.kind == 'volume'))
                YfCard.rows([
                  YfSwitchRow(
                    icon: Ph.arrowsDownUp,
                    title: 'Slide up and down on it',
                    detail: 'Changes the volume with your finger',
                    value: _b.slider,
                    onChanged: (v) => _set(_b.copyWith(slider: v)),
                  ),
                ]),
              if (_b.hasScript)
                Text(
                  'A script runs only after you allow it once in the deck on your computer.',
                  style: YfType.caption.copyWith(color: p.warn),
                ),
              Text(
                knowsItsState(_b)
                    ? 'It can look different while the stream, the mic or the camera is on.'
                    : 'A second state is for buttons that switch a stream, a recording, a scene, '
                          'the mic, the camera or the sound.',
                style: YfType.caption.copyWith(color: p.inkSoft),
              ),
            ],
            if (inFolder)
              YfQuietButton(
                label: 'Take it out of the folder',
                icon: Ph.folderMinus,
                onPage: true,
                onTap: () => unawaited(_out()),
              ),
          ],
        );
      },
    );
  }
}
