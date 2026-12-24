import 'dart:async';
import 'dart:math' as math;

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/phone_system.dart';
import 'package:yfph/core/rules.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/ui/parts.dart';
import 'package:yfph/ui/steps.dart';

/// The names that rules are read with.
class RuleWords {
  RuleWords(CoreState s, Map<String, Object?>? auto)
    : names = {for (final d in s.devices) d.id: d.name},
      tags = {
        for (final e in (s.settings['tags'] as Map<Object?, Object?>? ?? const {}).entries)
          '${e.key}': '${e.value}',
      },
      presets = s.presets,
      plugins = auto?.maps('plugins') ?? const [],
      computer = s.me.kind.isComputer
          ? s.me.kind
          : s.devices.where((d) => d.kind.isComputer && d.active).firstOrNull?.kind;

  final Map<String, String> names;
  final Map<String, String> tags;
  final List<Preset> presets;
  final List<Map<String, Object?>> plugins;
  final DeviceKind? computer;

  String _phone(String id, String any) => id.isEmpty ? any : names[id] ?? 'A phone';

  static const _days = ['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'];

  static String days(List<Object?> all) {
    final d = [for (final x in all) (x! as num).toInt()]..sort();
    return switch (d.join()) {
      '' || '1234567' => 'every day',
      '12345' => 'on weekdays',
      '67' => 'at the weekend',
      _ => 'on ${_and([for (final x in d) x == 7 ? 'Sunday' : _days[x - 1]])}',
    };
  }

  /// `When Zoom opens` without the first word.
  String event(Map<String, Object?> w) {
    final name = w.str('name', 'an app');
    switch (w['kind']) {
      case 'app':
        return w.yes('open', or: true) ? '$name opens' : '$name closes';
      case 'game':
        return 'a game starts';
      case 'device':
        final who = _phone(w.str('id'), 'any phone');
        return w.yes('here', or: true) ? '$who connects' : '$who leaves';
      case 'walk':
        return 'I walk away';
      case 'tag':
        return 'I tap ${w.str('name', 'a tag')}';
      case 'time':
        final d = w['days'] as List<Object?>? ?? const [];
        return 'it is ${w.str('at')}${d.isEmpty ? '' : ' ${days(d)}'}';
      case 'battery':
        return '${_phone(w.str('id'), 'a phone')} is under ${w.num0('under').round()}%';
      case 'in_use':
        return w['what'] == 'mic' ? 'an app uses the mic' : 'an app uses the camera';
      case 'plugin':
        final p = plugins.where((p) => p['id'] == w['plugin']).firstOrNull;
        final t = p?.maps('triggers').where((t) => t['id'] == w['event']).firstOrNull;
        return t?.str('name') ?? 'a plugin says so';
      default:
        return '';
    }
  }

  String when(Rule r) {
    final e = event(r.when);
    return e.isEmpty ? 'When I press run' : 'When $e';
  }

  String step(DeckStep s) => stepText(s, computer: computer, presets: presets, plugins: plugins);

  /// `start webcam and mic`.
  String then(Rule r) {
    if (r.then.isEmpty) return 'does nothing yet';
    // `start webcam, start mic` reads better as `start webcam and mic`.
    final groups = <List<String>>[];
    for (final s in r.then.take(3)) {
      final t = _low(step(s));
      final verb = '${t.split(' ').first} ';
      if (groups.isNotEmpty && groups.last.first.startsWith(verb)) {
        groups.last.add(t.substring(verb.length));
      } else {
        groups.add([t]);
      }
    }
    final all = [
      for (final g in groups) _and(g),
      if (r.then.length > 3) '${r.then.length - 3} more',
    ];
    return groups.any((g) => g.length > 1) ? all.join(', ') : _and(all);
  }

  String only(Map<String, Object?> c) => switch (c['kind']) {
    'time' => '${c.str('from')} to ${c.str('to')}',
    'days' => _cap(days(c['days'] as List<Object?>? ?? const [])),
    'app' => '${c.str('name')} is ${c.yes('open', or: true) ? 'open' : 'not open'}',
    'device' => '${_phone(c.str('id'), 'A phone')} is connected',
    _ => 'Something newer',
  };

  static String _and(List<String> all) =>
      all.length < 2 ? all.join() : '${all.sublist(0, all.length - 1).join(', ')} and ${all.last}';

  /// Small first letter, but not for names like OBS.
  static String _low(String s) =>
      s.length > 1 && s[1] == s[1].toLowerCase() ? s[0].toLowerCase() + s.substring(1) : s;

  static String _cap(String s) => s.isEmpty ? s : s[0].toUpperCase() + s.substring(1);
}

IconData whenIcon(Map<String, Object?> w) => switch (w['kind']) {
  'app' => iconForApp(w.str('name')),
  'game' => Ph.gameController,
  'device' => w.yes('here', or: true) ? Ph.deviceMobile : Ph.deviceMobileSlash,
  'walk' => Ph.personSimpleWalk,
  'tag' => Ph.contactlessPayment,
  'time' => Ph.clock,
  'battery' => Ph.batteryLow,
  'in_use' => w['what'] == 'mic' ? Ph.microphone : Ph.videoCamera,
  'plugin' => Ph.puzzlePiece,
  _ => Ph.play,
};

IconData onlyIcon(Map<String, Object?> c) => switch (c['kind']) {
  'time' => Ph.clock,
  'days' => Ph.calendar,
  'app' => iconForApp(c.str('name')),
  _ => Ph.deviceMobile,
};

const _kinds = <(String, String, IconData)>[
  ('app', 'An app opens or closes', Ph.appWindow),
  ('game', 'A game starts', Ph.gameController),
  ('walk', 'I walk away with my phone', Ph.personSimpleWalk),
  ('device', 'A phone connects or leaves', Ph.deviceMobile),
  ('tag', 'I tap an NFC tag', Ph.contactlessPayment),
  ('time', 'At a time', Ph.clock),
  ('battery', 'A phone is low on battery', Ph.batteryLow),
  ('in_use', 'An app uses the camera or mic', Ph.videoCamera),
];

/// A list to choose from in a sheet.
Future<T?> choose<T>(BuildContext context, String title, List<(T, String, IconData)> all) =>
    showYfSheet<T>(
      context,
      builder: (context) => ConstrainedBox(
        constraints: BoxConstraints(maxHeight: MediaQuery.sizeOf(context).height * .7),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          spacing: YfSpace.m,
          children: [
            Text(title, style: YfType.heading.copyWith(color: context.yf.ink)),
            Flexible(
              child: SingleChildScrollView(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  spacing: YfSpace.xs,
                  children: [
                    for (final (v, text, icon) in all)
                      YfRow(icon: icon, title: text, onTap: () => Navigator.of(context).pop(v)),
                  ],
                ),
              ),
            ),
          ],
        ),
      ),
    );

/// The id of a phone, empty for any. Null when it was closed.
Future<String?> _whichPhone(BuildContext context, CoreState s) async {
  final phones = [
    if (s.me.kind.isPhone) s.me,
    for (final d in s.devices)
      if (d.kind.isPhone) d,
  ];
  if (phones.length < 2) return phones.firstOrNull?.id ?? '';
  return choose(context, 'Which phone?', [
    ('', 'Any phone', Ph.devices),
    for (final d in phones) (d.id, d.name, Ph.deviceMobile),
  ]);
}

Future<String?> askTime(BuildContext context, String now) async {
  final p = now.split(':');
  final t = await showTimePicker(
    context: context,
    initialTime: TimeOfDay(
      hour: int.tryParse(p.first) ?? 9,
      minute: int.tryParse(p.length > 1 ? p[1] : '') ?? 0,
    ),
  );
  if (t == null) return null;
  return '${t.hour.toString().padLeft(2, '0')}:${t.minute.toString().padLeft(2, '0')}';
}

Future<List<int>?> _askDays(BuildContext context) => choose(context, 'On which days?', const [
  (<int>[], 'Every day', Ph.calendar),
  ([1, 2, 3, 4, 5], 'On weekdays', Ph.briefcase),
  ([6, 7], 'At the weekend', Ph.couch),
  ([1], 'On Monday', Ph.calendarBlank),
  ([2], 'On Tuesday', Ph.calendarBlank),
  ([3], 'On Wednesday', Ph.calendarBlank),
  ([4], 'On Thursday', Ph.calendarBlank),
  ([5], 'On Friday', Ph.calendarBlank),
  ([6], 'On Saturday', Ph.calendarBlank),
  ([7], 'On Sunday', Ph.calendarBlank),
]);

/// Asks what starts a rule. Null when it was closed.
Future<Map<String, Object?>?> askTrigger(
  BuildContext context,
  WidgetRef ref, {
  List<Map<String, Object?>> plugins = const [],
}) async {
  final s = ref.read(coreProvider).now;
  final phones = [s.me, ...s.devices];
  final tags = phones.any((d) => d.kind == DeviceKind.android);
  final got = await choose<Map<String, Object?>>(context, 'When should it start?', [
    for (final (k, title, icon) in _kinds)
      if (k != 'tag' || tags) ({'kind': k}, title, icon),
    for (final p in plugins)
      if (p.yes('runs'))
        for (final t in p.maps('triggers'))
          (
            {'kind': 'plugin', 'plugin': p['id'], 'event': t['id']},
            t.str('name'),
            iconByName(p.str('icon')),
          ),
  ]);
  if (got == null || !context.mounted) return null;
  switch (got['kind']) {
    case 'app':
      final app = await editStep(context, ref, const DeckStep(kind: 'app'));
      if (app == null || !context.mounted) return null;
      final name = app.args.str('name');
      final open = await choose(context, name, const [
        (true, 'When it opens', Ph.appWindow),
        (false, 'When it closes', Ph.xSquare),
      ]);
      return open == null ? null : {...got, 'name': name, 'open': open};
    case 'device':
      final id = await _whichPhone(context, s);
      if (id == null || !context.mounted) return null;
      final here = await choose(context, 'What does it do?', const [
        (true, 'It connects', Ph.link),
        (false, 'It leaves', Ph.linkBreak),
      ]);
      return here == null ? null : {...got, 'id': id, 'here': here};
    case 'tag':
      final tag = await askTag(context, ref);
      return tag == null ? null : {...got, ...tag};
    case 'time':
      final at = await askTime(context, '09:00');
      if (at == null || !context.mounted) return null;
      final days = await _askDays(context);
      return days == null ? null : {...got, 'at': at, 'days': days};
    case 'battery':
      final id = await _whichPhone(context, s);
      if (id == null || !context.mounted) return null;
      final under = await choose(context, 'Under how much?', [
        for (final v in const [50, 30, 20, 10])
          (v, '$v%', v > 20 ? Ph.batteryMedium : Ph.batteryLow),
      ]);
      return under == null ? null : {...got, 'id': id, 'under': under};
    case 'in_use':
      final what = await choose(context, 'What is used?', const [
        ('camera', 'The camera', Ph.videoCamera),
        ('mic', 'The mic', Ph.microphone),
      ]);
      return what == null ? null : {...got, 'what': what};
  }
  return got;
}

/// Asks for something that must be so. Null when it was closed.
Future<Map<String, Object?>?> askOnly(BuildContext context, WidgetRef ref) async {
  final got = await choose(context, 'Only if', const [
    ('time', 'It is between two times', Ph.clock),
    ('days', 'It is one of these days', Ph.calendar),
    ('app', 'An app is open or not', Ph.appWindow),
    ('device', 'A phone is connected', Ph.deviceMobile),
  ]);
  if (got == null || !context.mounted) return null;
  switch (got) {
    case 'time':
      final from = await askTime(context, '09:00');
      if (from == null || !context.mounted) return null;
      final to = await askTime(context, '18:00');
      return to == null ? null : {'kind': 'time', 'from': from, 'to': to};
    case 'days':
      final d = await _askDays(context);
      return d == null || d.isEmpty ? null : {'kind': 'days', 'days': d};
    case 'app':
      final app = await editStep(context, ref, const DeckStep(kind: 'app'));
      if (app == null || !context.mounted) return null;
      final name = app.args.str('name');
      final open = await choose(context, name, const [
        (true, 'It is open', Ph.appWindow),
        (false, 'It is not open', Ph.xSquare),
      ]);
      return open == null ? null : {'kind': 'app', 'name': name, 'open': open};
    default:
      final id = await _whichPhone(context, ref.read(coreProvider).now);
      return id == null ? null : {'kind': 'device', 'id': id};
  }
}

/// Reads a new tag on this phone, or chooses one that is known. Gives its id and name.
Future<Map<String, Object?>?> askTag(BuildContext context, WidgetRef ref) async {
  final core = ref.read(coreProvider);
  final known = RuleWords(core.now, null).tags;
  final here = core.now.me.kind == DeviceKind.android;
  if (!here && known.isEmpty) {
    say(context, 'Add the tag on your Android phone first, in Automations there.');
    return null;
  }
  var id = known.isEmpty
      ? '+'
      : await choose(context, 'Which tag?', [
          for (final e in known.entries) (e.key, _name(e.value), Ph.contactlessPayment),
          if (here) ('+', 'A new tag', Ph.plus),
        ]);
  if (id == null || !context.mounted) return null;
  if (id != '+') return {'id': id, 'name': known[id] ?? 'a tag'};
  id = await showYfSheet<String>(context, builder: (_) => const _NewTag());
  if (id == null || !context.mounted) return null;
  final name = await askText(
    context,
    title: 'What is this tag?',
    yes: 'Save',
    start: 'the desk tag',
    max: 24,
  );
  ref.keep('tags', {...known, id: name ?? 'a tag'});
  return {'id': id, 'name': name ?? 'a tag'};
}

String _name(String s) => s.isEmpty ? s : s[0].toUpperCase() + s.substring(1);

class _NewTag extends StatefulWidget {
  const _NewTag();

  @override
  State<_NewTag> createState() => _NewTagState();
}

class _NewTagState extends State<_NewTag> {
  final _phone = PhoneSystem.instance;
  StreamSubscription<Object?>? _sub;
  String _state = 'on';

  @override
  void initState() {
    super.initState();
    _sub = _phone.on('tag_new').listen((id) {
      if (mounted && id is String && id.isNotEmpty) Navigator.of(context).pop(id);
    });
    unawaited(_start());
  }

  Future<void> _start() async {
    final id = List.generate(
      4,
      (_) => math.Random.secure().nextInt(256),
    ).map((b) => b.toRadixString(16).padLeft(2, '0')).join();
    final got = await _phone.call<String>('tags', {'on': true, 'write': id});
    if (mounted) setState(() => _state = got ?? 'none');
  }

  @override
  void dispose() {
    unawaited(_sub?.cancel());
    // It still listens for known tags, but writes to none.
    unawaited(_phone.call<String>('tags', {'on': true}));
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => Column(
    mainAxisSize: MainAxisSize.min,
    crossAxisAlignment: CrossAxisAlignment.stretch,
    spacing: YfSpace.m,
    children: [
      Text(switch (_state) {
        'none' => 'This phone cannot read tags',
        'off' => 'NFC is off',
        _ => 'Hold the phone to the tag',
      }, style: YfType.heading.copyWith(color: context.yf.ink)),
      Text(switch (_state) {
        'none' => 'It has no NFC. Another Android phone can add the tag.',
        'off' => 'Turn it on in the settings of the phone, then come back.',
        _ =>
          'The back of the phone, near the camera, is the best place. An empty tag gets a '
              'short note, so that it opens yfph later.',
      }, style: YfType.body.copyWith(color: context.yf.inkSoft)),
      if (_state == 'off')
        YfPrimaryButton(
          label: 'Open settings',
          icon: Ph.gear,
          onTap: () => unawaited(_phone.call<void>('settings', 'nfc')),
        )
      else if (_state == 'on')
        const Center(child: YfBadge(Ph.contactlessPayment, size: 72, filled: true)),
    ],
  );
}

/// When, only if, then, and what else belongs to one rule.
class RuleEditor extends ConsumerWidget {
  const RuleEditor({super.key, required this.rule, required this.words, required this.onChanged});

  final Rule rule;
  final RuleWords words;
  final ValueChanged<Rule> onChanged;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final r = rule;
    final computer = ref.read(coreProvider).now.me.kind.isComputer;
    Future<void> when() async {
      final got = await askTrigger(context, ref, plugins: words.plugins);
      if (got != null) onChanged(r.copyWith(when: got));
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.cards,
      children: [
        const YfSection('When'),
        YfCard.rows([
          if (words.event(r.when).isEmpty)
            YfQuietButton(
              label: 'Choose what starts it',
              icon: Ph.plus,
              onTap: () => unawaited(when()),
            )
          else
            YfRow(
              icon: whenIcon(r.when),
              title: _name(words.event(r.when)),
              detail: _about(r.when, words),
              trailing: InlineButton(label: 'Change', onTap: () => unawaited(when())),
            ),
        ]),
        const YfSection('Only if', note: 'If you like'),
        YfCard.rows([
          for (final (i, c) in r.only.indexed)
            YfRow(
              icon: onlyIcon(c),
              title: words.only(c),
              trailing: YfIconButton(
                icon: Ph.x,
                label: 'Remove ${words.only(c)}',
                onTap: () => onChanged(r.copyWith(only: [...r.only]..removeAt(i))),
              ),
            ),
          YfQuietButton(
            label: 'Add a condition',
            icon: Ph.plus,
            onTap: () async {
              final got = await askOnly(context, ref);
              if (got != null) onChanged(r.copyWith(only: [...r.only, got]));
            },
          ),
        ]),
        const YfSection('Then', note: 'In order'),
        YfCard(
          child: StepList(
            steps: r.then,
            plugins: words.plugins,
            onChanged: (l) => onChanged(r.copyWith(then: l)),
          ),
        ),
        if (r.ends || r.hasScript)
          YfCard.rows([
            if (r.ends)
              YfSwitchRow(
                icon: Ph.arrowUUpLeft,
                title: 'Take it back afterwards',
                detail: _until(r.when, words),
                value: r.undo,
                onChanged: (v) => onChanged(r.copyWith(undo: v)),
              ),
            if (r.hasScript && computer)
              YfSwitchRow(
                icon: Ph.shieldCheck,
                title: 'Allow its script',
                detail: 'It can do anything on this computer',
                value: r.scripts,
                onChanged: (v) => onChanged(r.copyWith(scripts: v)),
              ),
          ]),
        if (r.hasScript && !computer && !r.scripts)
          Text(
            'A script runs only after you allow it in Automations on your computer.',
            style: YfType.caption.copyWith(color: context.yf.warn),
          ),
      ],
    );
  }

  static String? _about(Map<String, Object?> w, RuleWords words) => switch (w['kind']) {
    'walk' => 'Your phone feels ten steps in a row',
    'game' => 'From Steam, Epic, GOG and other game folders',
    'tag' => 'Opens yfph if it is closed',
    'in_use' =>
      words.computer == DeviceKind.macos && w['what'] == 'mic' ? 'The real mics of this Mac' : null,
    'time' => 'While your computer is on',
    _ => null,
  };

  static String _until(Map<String, Object?> w, RuleWords words) => switch (w['kind']) {
    'app' =>
      w.yes('open', or: true)
          ? 'When ${w.str('name')} closes'
          : 'When ${w.str('name')} opens again',
    'game' => 'When the game ends',
    'device' => w.yes('here', or: true) ? 'When it leaves' : 'When it is back',
    'battery' => 'When it charges',
    _ => 'When the app is done',
  };
}

/// What ran lately.
Future<void> showRuns(BuildContext context, List<Map<String, Object?>> log) => showYfSheet<void>(
  context,
  builder: (context) => ConstrainedBox(
    constraints: BoxConstraints(maxHeight: MediaQuery.sizeOf(context).height * .7),
    child: Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.m,
      children: [
        Text('What ran', style: YfType.heading.copyWith(color: context.yf.ink)),
        if (log.isEmpty)
          Text(
            'Nothing yet. The last 50 runs are listed here.',
            style: YfType.body.copyWith(color: context.yf.inkSoft),
          )
        else
          Flexible(
            child: SingleChildScrollView(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                spacing: YfSpace.s,
                children: [
                  for (final e in log)
                    YfRow(
                      icon: e.yes('ok') ? Ph.checkCircle : Ph.warningCircle,
                      title: e.str('name', 'An automation'),
                      detail: [
                        _at(e.num0('at').toInt()),
                        if (!e.yes('ok')) e.str('why'),
                      ].join(', '),
                    ),
                ],
              ),
            ),
          ),
      ],
    ),
  ),
);

String _at(int ms) {
  final t = DateTime.fromMillisecondsSinceEpoch(ms);
  final now = DateTime.now();
  final time = '${t.hour.toString().padLeft(2, '0')}:${t.minute.toString().padLeft(2, '0')}';
  final today = t.year == now.year && t.month == now.month && t.day == now.day;
  return today ? time : '${t.day}.${t.month}., $time';
}

/// Plugins of the computer: add, allow, change, remove.
class PluginsCard extends ConsumerWidget {
  const PluginsCard({super.key, required this.plugins, required this.last, this.title});

  final String? title;

  final List<Map<String, Object?>> plugins;

  /// What stands at the end, like the way to make one.
  final List<Widget> last;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final core = ref.read(coreProvider);
    return YfCard.rows([
      if (title != null) Text(title!, style: YfType.heading.copyWith(color: context.yf.ink)),
      for (final p in plugins)
        YfRow(
          icon: iconByName(p.str('icon', 'puzzlePiece')),
          title: p.str('name'),
          detail: p['problem'] is String
              ? p.str('problem')
              : (p['asks'] as List<Object?>? ?? const []).isNotEmpty && p.yes('on')
              ? 'Waits for your yes'
              : p.str('about'),
          trailing: YfPill(
            !p.yes('added')
                ? 'Get'
                : p['problem'] is String
                ? 'Stopped'
                : p.yes('on')
                ? 'Added'
                : 'Off',
            accent: p.yes('added') && p.yes('on') && p['problem'] is! String,
          ),
          onTap: () async {
            if (!p.yes('added')) {
              if (!await tryIt(context, () => core.ask('plugins.get', {'id': p['id']}))) {
                return;
              }
              if (!context.mounted) return;
            }
            await showYfSheet<void>(context, builder: (_) => _PluginSheet(p.str('id')));
          },
        ),
      ...last,
    ]);
  }
}

class _PluginSheet extends ConsumerWidget {
  const _PluginSheet(this.id);

  final String id;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final p = context.yf;
    final core = ref.read(coreProvider);
    final here = core.now.me.kind.isComputer;
    final v = (ref.watch(topicProvider('auto'))?.maps('plugins') ?? const [])
        .where((x) => x['id'] == id && x.yes('added'))
        .firstOrNull;
    if (v == null) {
      return const SizedBox(height: 120, child: Center(child: CircularProgressIndicator()));
    }
    final asks = v['asks'] as List<Object?>? ?? const [];
    final may = v['permissions'] as List<Object?>? ?? const [];
    Future<bool> go(String what, [Map<String, Object?> args = const {}]) =>
        tryIt(context, () => core.ask('plugins.$what', {'id': id, ...args}));
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.m,
      children: [
        Text(v.str('name'), style: YfType.heading.copyWith(color: p.ink)),
        if (v.str('about').isNotEmpty)
          Text(v.str('about'), style: YfType.body.copyWith(color: p.inkSoft)),
        if (v['problem'] case final String why)
          Text(why, style: YfType.body.copyWith(color: p.warn)),
        YfSwitchRow(
          icon: Ph.power,
          title: 'On',
          value: v.yes('on'),
          onChanged: (on) => unawaited(go('turn', {'on': on})),
        ),
        for (final m in may)
          YfRow(
            icon: Ph.shieldCheck,
            title: '$m',
            detail: asks.contains(m) ? 'Not allowed yet' : 'Allowed',
          ),
        if (may.isEmpty)
          const YfRow(icon: Ph.shieldCheck, title: 'It needs nothing from your computer'),
        if (asks.isNotEmpty)
          here
              ? YfPrimaryButton(
                  label: 'Allow this',
                  icon: Ph.check,
                  onTap: () => unawaited(go('allow')),
                )
              : Text(
                  'Allow it in Automations on your computer. Only that window can say yes.',
                  style: YfType.caption.copyWith(color: p.warn),
                ),
        for (final s in v.maps('settings'))
          YfRow(
            icon: Ph.textbox,
            title: s.str('name'),
            detail: s.str('value').isEmpty ? 'For example ${s.str('hint')}' : s.str('value'),
            trailing: InlineButton(
              label: 'Change',
              onTap: () async {
                final got = await askText(
                  context,
                  title: s.str('name'),
                  yes: 'Save',
                  start: s.str('value'),
                  hint: s.str('hint'),
                  max: 200,
                );
                if (got != null) await go('set', {'key': s['id'], 'value': got});
              },
            ),
          ),
        YfQuietButton(
          label: 'Remove',
          icon: Ph.trash,
          danger: true,
          onTap: () async {
            final nav = Navigator.of(context);
            if (await go('remove')) nav.pop();
          },
        ),
      ],
    );
  }
}
