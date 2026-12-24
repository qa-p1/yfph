import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart' hide TextInput;
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/desk/phone/phone_notes.dart';
import 'package:yfph/desk/phone/sample_phone.dart';
import 'package:yfph/media/camera_view.dart';
import 'package:yfph/ui/parts.dart';

const _live = {RoleRun.on, RoleRun.starting, RoleRun.paused};

/// An Android phone on the screen of this computer: see it, use it, and answer what comes in
/// (`PCPhone.png`).
class PcPhoneScreen extends ConsumerStatefulWidget {
  const PcPhoneScreen({super.key});

  @override
  ConsumerState<PcPhoneScreen> createState() => _PcPhoneScreenState();
}

class _PcPhoneScreenState extends ConsumerState<PcPhoneScreen> {
  String? _chosen;
  bool _filming = false;
  bool _busy = false;

  CoreApi get _core => ref.read(coreProvider);

  Future<void> _shot(Device phone) => tryIt(context, () async {
    final got = await _core.ask('phone.shot', {'phone': phone.id});
    if (mounted) say(context, 'Saved as ${_name(got.str('path'))} in your pictures');
  });

  Future<void> _film(Device phone, bool on) async {
    setState(() => _busy = true);
    await tryIt(context, () async {
      final got = await _core.ask('phone.record', {'phone': phone.id, 'on': on});
      _filming = on;
      if (!on && mounted) say(context, 'Saved as ${_name(got.str('path'))} in your videos');
    });
    if (mounted) setState(() => _busy = false);
  }

  static String _name(String path) => path.split(RegExp(r'[/\\]')).last;

  Future<void> _ring(Device phone) async {
    if (await tryIt(context, () => _core.run(RingDevice(phone.id))) && mounted) {
      say(context, '${phone.name} rings');
    }
  }

  @override
  Widget build(BuildContext context) {
    final state = ref.live;
    final phones = [
      for (final d in state.devices)
        if (d.kind.isPhone && d.link == LinkStatus.connected) d,
    ];
    final android = phones.where((d) => d.kind == DeviceKind.android).toList();
    final phone = android.where((d) => d.id == _chosen).firstOrNull ?? android.firstOrNull;
    final role = phone == null ? null : state.roles[phone.id]?[RoleId.phoneScreen];
    final on = role?.run == RoleRun.on;
    if (!on) _filming = false;
    final ring = phone ?? phones.firstOrNull;

    final buttons = <Widget>[
      const YfPill('Android only'),
      if (on) ...[
        InlineButton(label: 'Screenshot', icon: Ph.crop, onPage: true, onTap: () => _shot(phone!)),
        InlineButton(
          label: _filming ? 'Stop recording' : 'Record',
          icon: _filming ? Ph.stop : Ph.record,
          onPage: true,
          danger: _filming,
          onTap: _busy ? null : () => _film(phone!, !_filming),
        ),
      ],
      if (ring != null)
        InlineButton(
          label: 'Ring it',
          icon: Ph.bellRinging,
          onPage: true,
          onTap: () => _ring(ring),
        ),
    ];
    // The side of the window takes a part, and large text needs more.
    final media = MediaQuery.of(context);
    final roomy = media.size.width / media.textScaler.scale(1) >= 900;

    return YfPage(
      title: 'My phone',
      back: false,
      maxWidth: 1120,
      actions: roomy ? buttons : const [],
      children: [
        if (!roomy) Wrap(spacing: YfSpace.s, runSpacing: YfSpace.s, children: buttons),
        if (android.length > 1)
          YfChips<String>(
            choices: [for (final d in android) YfChoice(d.id, d.name, icon: Ph.deviceMobile)],
            value: phone!.id,
            onChanged: (id) => setState(() => _chosen = id),
          ),
        if (phone == null)
          YfCard(
            child: Column(
              spacing: YfSpace.m,
              children: [
                YfEmpty(
                  icon: Ph.deviceMobile,
                  title: phones.isEmpty ? 'No phone is connected' : 'This needs an Android phone',
                  detail: phones.isEmpty
                      ? 'Connect one to see its screen and answer messages here.'
                      : 'iPhone lets no app show or touch its screen, or read notifications.',
                ),
                if (phones.isEmpty)
                  YfPrimaryButton(
                    label: 'Add a device',
                    icon: Ph.plus,
                    onTap: () => context.go('/desk/pair'),
                  ),
              ],
            ),
          )
        else
          _Phone(key: ValueKey(phone.id), phone: phone, role: role),
      ],
    );
  }
}

class _Phone extends ConsumerStatefulWidget {
  const _Phone({super.key, required this.phone, required this.role});

  final Device phone;
  final RoleStatus? role;

  @override
  ConsumerState<_Phone> createState() => _PhoneState();
}

class _PhoneState extends ConsumerState<_Phone> {
  late final CoreApi _core = ref.read(coreProvider);
  late final _notes = PhoneNotes(_core, widget.phone.id);
  String? _open;

  @override
  void dispose() {
    _notes.dispose();
    super.dispose();
  }

  Future<void> _settings(String page) => tryIt(context, () async {
    await _core.ask('phone.settings', {'page': page}, widget.phone.id);
    if (mounted) say(context, 'Look at your phone and switch on yfph there.');
  });

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: _notes,
    builder: (context, _) {
      final on = widget.role?.run == RoleRun.on;
      final access = _notes.access;
      final call = _notes.call;
      final all = _notes.notes;
      final open = _notes.of(_open ?? '') ?? all.where((n) => n.canReply).firstOrNull;
      final left = Column(
        spacing: YfSpace.m,
        children: [
          _Frame(phone: widget.phone, role: widget.role, touch: access?.touch ?? true),
          Text(
            !on
                ? 'Your phone asks you first, each time.'
                : access?.touch ?? true
                ? 'Click and type right onto it.'
                : 'You only see it so far.',
            textAlign: TextAlign.center,
            style: YfType.caption.copyWith(color: context.yf.inkSoft),
          ),
        ],
      );
      final right = Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.blocks,
        children: [
          if (widget.role?.problem case final f? when !on) FailureCard(failure: f),
          if (on && access != null && !access.touch)
            _Allow(
              icon: Ph.handTap,
              title: 'Use it from here',
              detail:
                  'Android wants you to allow this once: Settings, Accessibility, yfph. Before that you '
                  'only see the screen.',
              onTap: () => _settings('touch'),
            ),
          if (call != null) _Call(note: call, notes: _notes),
          if (access != null && !access.notes)
            _Allow(
              icon: Ph.bell,
              title: 'Notifications here',
              detail: 'Read and answer them on this computer. Nothing is kept.',
              onTap: () => _settings('notes'),
            )
          else
            _Notes(
              notes: _notes,
              all: all,
              loading: access == null,
              open: open?.key,
              onOpen: (n) => setState(() => _open = n.key),
            ),
          if (open != null && open.canReply)
            _Talk(key: ValueKey(open.key), note: open, notes: _notes),
        ],
      );
      return LayoutBuilder(
        builder: (context, box) => box.maxWidth < 760
            ? Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                spacing: YfSpace.blocks,
                children: [left, right],
              )
            : Row(
                crossAxisAlignment: CrossAxisAlignment.start,
                spacing: YfSpace.xl,
                children: [
                  Expanded(flex: 2, child: left),
                  Expanded(flex: 3, child: right),
                ],
              ),
      );
    },
  );
}

class _Allow extends StatelessWidget {
  const _Allow({
    required this.icon,
    required this.title,
    required this.detail,
    required this.onTap,
  });

  final IconData icon;
  final String title;
  final String detail;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) => YfCard(
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.m,
      children: [
        YfRow(icon: icon, title: title, detail: detail),
        InlineButton(
          label: 'Open that page on the phone',
          icon: Ph.arrowSquareOut,
          primary: true,
          onTap: onTap,
        ),
      ],
    ),
  );
}

/// The picture of the phone, that takes clicks and keys.
class _Frame extends ConsumerStatefulWidget {
  const _Frame({required this.phone, required this.role, required this.touch});

  final Device phone;
  final RoleStatus? role;
  final bool touch;

  @override
  ConsumerState<_Frame> createState() => _FrameState();
}

class _FrameState extends ConsumerState<_Frame> {
  late final CoreApi _core = ref.read(coreProvider);
  final _focus = FocusNode();
  Size _size = const Size(9, 19.5);
  bool _down = false;
  Offset _last = Offset.zero;
  DateTime _sent = DateTime(0);
  Timer? _wheelEnd;
  Offset _wheel = Offset.zero;

  @override
  void dispose() {
    _wheelEnd?.cancel();
    _focus.dispose();
    super.dispose();
  }

  void _tell(String topic, Map<String, Object?> v) => _core.hint(topic, v, widget.phone.id);

  void _touch(String what, Offset at) {
    _last = at;
    _sent = DateTime.now();
    _tell('phone.touch', {'do': what, 'x': at.dx, 'y': at.dy});
  }

  Offset _part(Offset local, Size box) =>
      Offset((local.dx / box.width).clamp(0.0, 1.0), (local.dy / box.height).clamp(0.0, 1.0));

  void _onDown(PointerDownEvent e, Size box) {
    _focus.requestFocus();
    if (e.buttons & kSecondaryButton != 0) return _tell('phone.key', const {'key': 'back'});
    _endWheel();
    _down = true;
    _touch('down', _part(e.localPosition, box));
  }

  void _onMove(PointerMoveEvent e, Size box) {
    if (!_down) return;
    final at = _part(e.localPosition, box);
    // More would only wait in line on the phone.
    if (DateTime.now().difference(_sent) < const Duration(milliseconds: 16)) {
      _last = at;
      return;
    }
    _touch('move', at);
  }

  void _onUp() {
    if (!_down) return;
    _down = false;
    _touch('up', _last);
  }

  /// The wheel is a finger that pushes the page.
  void _onWheel(PointerScrollEvent e, Size box) {
    if (_down) return;
    if (_wheelEnd == null) {
      _wheel = _part(e.localPosition, box);
      _touch('down', _wheel);
    }
    _wheel -= Offset(e.scrollDelta.dx / box.width, e.scrollDelta.dy / box.height) * 0.6;
    final out = _wheel.dy < 0.02 || _wheel.dy > 0.98;
    _wheel = Offset(_wheel.dx.clamp(0.02, 0.98), _wheel.dy.clamp(0.02, 0.98));
    _touch('move', _wheel);
    _wheelEnd?.cancel();
    if (out) {
      _wheelEnd = Timer(Duration.zero, _endWheel);
    } else {
      _wheelEnd = Timer(const Duration(milliseconds: 120), _endWheel);
    }
  }

  void _endWheel() {
    if (_wheelEnd == null) return;
    _wheelEnd!.cancel();
    _wheelEnd = null;
    _touch('up', _wheel);
  }

  KeyEventResult _onKey(FocusNode _, KeyEvent e) {
    if (e is KeyUpEvent) return KeyEventResult.ignored;
    final keys = HardwareKeyboard.instance;
    if (keys.isControlPressed || keys.isMetaPressed || keys.isAltPressed) {
      return KeyEventResult.ignored;
    }
    final named = switch (e.logicalKey) {
      LogicalKeyboardKey.enter || LogicalKeyboardKey.numpadEnter => 'enter',
      LogicalKeyboardKey.backspace => 'delete',
      LogicalKeyboardKey.escape => 'back',
      _ => null,
    };
    if (named != null) {
      _tell('phone.key', {'key': named});
      return KeyEventResult.handled;
    }
    final c = e.character;
    if (c == null || c.isEmpty || c.codeUnitAt(0) < 0x20) return KeyEventResult.ignored;
    _tell('phone.text', {'text': c});
    return KeyEventResult.handled;
  }

  Future<void> _show() =>
      tryIt(context, () => _core.run(StartRole(widget.phone.id, RoleId.phoneScreen, const {})));

  @override
  Widget build(BuildContext context) {
    final night = YfBrand.yfph.dark;
    final run = widget.role?.run ?? RoleRun.off;
    final on = run == RoleRun.on;
    final wide = _size.width > _size.height;
    final tall = math.min(MediaQuery.sizeOf(context).height * 0.68, 620.0);
    return Column(
      spacing: YfSpace.m,
      children: [
        ConstrainedBox(
          constraints: BoxConstraints(maxHeight: wide ? 340 : tall),
          child: DecoratedBox(
            decoration: BoxDecoration(
              color: night.surface,
              borderRadius: BorderRadius.circular(YfRadii.picture + YfSpace.s),
            ),
            child: Padding(
              padding: const EdgeInsets.all(YfSpace.s),
              child: AspectRatio(
                aspectRatio: _size.aspectRatio,
                child: ClipRRect(
                  borderRadius: BorderRadius.circular(YfRadii.picture),
                  child: on
                      ? LayoutBuilder(builder: (context, c) => _picture(c.biggest))
                      : _start(run),
                ),
              ),
            ),
          ),
        ),
        if (on && widget.touch)
          Row(
            mainAxisAlignment: MainAxisAlignment.center,
            spacing: YfSpace.s,
            children: [
              for (final (key, icon, label) in const [
                ('back', Ph.caretLeft, 'Back'),
                ('home', Ph.circle, 'Home'),
                ('recents', Ph.square, 'Open apps'),
                ('lock', Ph.lockSimple, 'Lock the phone'),
              ])
                YfIconButton(
                  icon: icon,
                  label: label,
                  color: context.yf.surface,
                  onTap: () => _tell('phone.key', {'key': key}),
                ),
              YfIconButton(
                icon: Ph.stop,
                label: 'Stop showing the phone',
                color: context.yf.surface,
                onTap: () =>
                    tryIt(context, () => _core.run(StopRole(widget.phone.id, RoleId.phoneScreen))),
              ),
            ],
          )
        else if (on)
          InlineButton(
            label: 'Stop',
            icon: Ph.stop,
            onPage: true,
            onTap: () =>
                tryIt(context, () => _core.run(StopRole(widget.phone.id, RoleId.phoneScreen))),
          ),
      ],
    );
  }

  Widget _picture(Size box) {
    final picture = CameraView(
      deviceId: 'phone:${widget.phone.id}',
      fit: BoxFit.fill,
      label: 'Screen of ${widget.phone.name}',
      // A still screen sends nothing new.
      staleTimeout: const Duration(days: 1),
      waiting: _core is FakeCore
          ? const SamplePhone()
          : ColoredBox(
              color: YfBrand.yfph.dark.raised,
              child: const Center(child: CircularProgressIndicator()),
            ),
      onSize: (s) => setState(() => _size = s),
    );
    if (!widget.touch) return picture;
    return Focus(
      focusNode: _focus,
      onKeyEvent: _onKey,
      child: Listener(
        behavior: HitTestBehavior.opaque,
        onPointerDown: (e) => _onDown(e, box),
        onPointerMove: (e) => _onMove(e, box),
        onPointerUp: (_) => _onUp(),
        onPointerCancel: (_) => _onUp(),
        onPointerSignal: (e) {
          if (e is! PointerScrollEvent) return;
          GestureBinding.instance.pointerSignalResolver.register(
            e,
            (e) => _onWheel(e as PointerScrollEvent, box),
          );
        },
        child: picture,
      ),
    );
  }

  Widget _start(RoleRun run) => Theme(
    data: yfTheme(YfBrand.yfph.dark),
    child: Builder(
      builder: (context) {
        final p = context.yf;
        final waits = _live.contains(run);
        return ColoredBox(
          color: p.raised,
          child: Padding(
            padding: const EdgeInsets.all(YfSpace.l),
            child: Column(
              mainAxisAlignment: MainAxisAlignment.center,
              spacing: YfSpace.m,
              children: [
                const YfBadge(Ph.deviceMobileCamera, size: 56, filled: true),
                Text(
                  waits ? 'Look at your phone' : widget.phone.name,
                  textAlign: TextAlign.center,
                  style: YfType.heading.copyWith(color: p.ink),
                ),
                Text(
                  waits
                      ? widget.role?.problem?.message ?? 'Allow it there to go on.'
                      : 'See and use its screen here.',
                  textAlign: TextAlign.center,
                  style: YfType.body.copyWith(color: p.inkSoft),
                ),
                if (waits)
                  InlineButton(
                    label: 'Cancel',
                    onTap: () => tryIt(
                      context,
                      () => _core.run(StopRole(widget.phone.id, RoleId.phoneScreen)),
                    ),
                  )
                else
                  InlineButton(
                    label: 'Show the screen',
                    icon: Ph.play,
                    primary: true,
                    onTap: () => unawaited(_show()),
                  ),
              ],
            ),
          ),
        );
      },
    ),
  );
}

class _Notes extends StatelessWidget {
  const _Notes({
    required this.notes,
    required this.all,
    required this.loading,
    required this.open,
    required this.onOpen,
  });

  final PhoneNotes notes;
  final List<Note> all;
  final bool loading;
  final String? open;
  final ValueChanged<Note> onOpen;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return YfCard(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.s,
        children: [
          Row(
            children: [
              Expanded(
                child: Text('Notifications', style: YfType.title.copyWith(color: p.ink)),
              ),
              if (all.isNotEmpty) YfPill('${all.length} new', accent: true),
            ],
          ),
          if (all.isEmpty)
            Text(
              loading ? 'Asking your phone…' : 'Nothing new. What comes in shows up here.',
              style: YfType.body.copyWith(color: p.inkSoft),
            ),
          for (final n in all.take(8))
            Semantics(
              container: true,
              explicitChildNodes: true,
              selected: n.key == open,
              child: Row(
                spacing: YfSpace.m,
                children: [
                  _Icon(bytes: notes.icon(n.appId)),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          n.title.isEmpty ? n.app : n.title,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: YfType.strong.copyWith(color: p.ink),
                        ),
                        Text(
                          n.text,
                          maxLines: 2,
                          overflow: TextOverflow.ellipsis,
                          style: YfType.caption.copyWith(color: p.inkSoft),
                        ),
                      ],
                    ),
                  ),
                  if (n.canReply) InlineButton(label: 'Reply', onTap: () => onOpen(n)),
                  YfIconButton(
                    icon: Ph.x,
                    label: 'Remove ${n.title}',
                    onTap: () => tryIt(context, () => notes.dismiss(n)),
                  ),
                ],
              ),
            ),
          if (all.length > 8)
            Text(
              '${all.length - 8} more on your phone',
              style: YfType.caption.copyWith(color: p.inkSoft),
            ),
        ],
      ),
    );
  }
}

class _Icon extends StatelessWidget {
  const _Icon({required this.bytes});

  final Uint8List? bytes;

  @override
  Widget build(BuildContext context) => switch (bytes) {
    null => const YfBadge(Ph.bell, size: 40),
    final b => ClipRRect(
      borderRadius: BorderRadius.circular(YfRadii.chip),
      child: Image.memory(
        b,
        width: 40,
        height: 40,
        gaplessPlayback: true,
        excludeFromSemantics: true,
      ),
    ),
  };
}

class _Call extends StatelessWidget {
  const _Call({required this.note, required this.notes});

  final Note note;
  final PhoneNotes notes;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final rings = note.call == 'ringing';
    final who = Row(
      spacing: YfSpace.m,
      children: [
        YfBadge(Ph.phoneIncoming, size: 52, filled: rings),
        Expanded(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(
                rings ? '${note.title} is calling' : 'In a call with ${note.title}',
                style: YfType.title.copyWith(color: p.ink),
              ),
              Text('You talk on your phone', style: YfType.caption.copyWith(color: p.inkSoft)),
            ],
          ),
        ),
      ],
    );
    final buttons = Wrap(
      spacing: YfSpace.s,
      runSpacing: YfSpace.s,
      children: [
        if (rings)
          InlineButton(
            label: 'Answer',
            primary: true,
            onTap: () => tryIt(context, () => notes.answer(note, yes: true)),
          ),
        InlineButton(
          label: rings ? 'Decline' : 'Hang up',
          danger: true,
          onTap: () => tryIt(context, () => notes.answer(note, yes: false)),
        ),
      ],
    );
    return YfCard(
      child: LayoutBuilder(
        builder: (context, box) => box.maxWidth / MediaQuery.textScalerOf(context).scale(1) > 440
            ? Row(
                spacing: YfSpace.m,
                children: [
                  Expanded(child: who),
                  buttons,
                ],
              )
            : Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                spacing: YfSpace.m,
                children: [who, buttons],
              ),
      ),
    );
  }
}

/// What was said, and a line to answer in.
class _Talk extends StatefulWidget {
  const _Talk({super.key, required this.note, required this.notes});

  final Note note;
  final PhoneNotes notes;

  @override
  State<_Talk> createState() => _TalkState();
}

class _TalkState extends State<_Talk> {
  final _text = TextEditingController();
  final _focus = FocusNode();
  bool _busy = false;

  @override
  void dispose() {
    _text.dispose();
    _focus.dispose();
    super.dispose();
  }

  Future<void> _send() async {
    final text = _text.text.trim();
    if (text.isEmpty || _busy) return;
    setState(() => _busy = true);
    final ok = await tryIt(context, () => widget.notes.reply(widget.note, text));
    if (!mounted) return;
    setState(() => _busy = false);
    if (ok) _text.clear();
    _focus.requestFocus();
  }

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return YfCard(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.s,
        children: [
          Text('Messages', style: YfType.title.copyWith(color: p.ink)),
          for (final l in widget.notes.talk(widget.note))
            Align(
              alignment: l.mine ? Alignment.centerRight : Alignment.centerLeft,
              child: Container(
                constraints: const BoxConstraints(maxWidth: 420),
                padding: const EdgeInsets.symmetric(horizontal: YfSpace.m, vertical: YfSpace.s),
                decoration: BoxDecoration(
                  color: l.mine ? p.accent : p.raised,
                  borderRadius: BorderRadius.circular(YfRadii.primary),
                ),
                child: Text(
                  l.text,
                  style: YfType.body.copyWith(color: l.mine ? p.onAccent : p.ink),
                ),
              ),
            ),
          Row(
            spacing: YfSpace.s,
            children: [
              Expanded(
                child: TextField(
                  controller: _text,
                  focusNode: _focus,
                  textInputAction: TextInputAction.send,
                  onSubmitted: (_) => unawaited(_send()),
                  decoration: InputDecoration(hintText: 'Message ${widget.note.title}'),
                ),
              ),
              YfIconButton(
                icon: Ph.paperPlaneTilt,
                label: 'Send',
                color: p.accent,
                iconColor: p.onAccent,
                onTap: _busy ? null : () => unawaited(_send()),
              ),
            ],
          ),
        ],
      ),
    );
  }
}
