import 'package:flutter_test/flutter_test.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/input_roles.dart';
import 'package:yfph/core/models.dart';

void main() {
  late CoreState state;
  late List<InputEvent> sent;
  late List<String> did;
  bool linked = true;

  void set(RoleId r, RoleRun run) => state = state.copyWith(
    roles: {
      state.me.id: {r: RoleStatus(run: run)},
    },
  );

  InputRoles make() => InputRoles(
    now: () => state,
    start: (r) async {
      did.add('start ${r.wire}');
      if (!linked) throw AppFailure.fromCode(FailureCode.linkLost);
      await Future<void>.delayed(const Duration(milliseconds: 50));
      set(r, RoleRun.on);
    },
    stop: (r) async {
      did.add('stop ${r.wire}');
      set(r, RoleRun.off);
    },
    send: sent.add,
  );

  setUp(() {
    state = FakeCore.connected().copyWith(roles: const {});
    (sent, did, linked) = ([], [], true);
  });

  testWidgets('the first touch says that the phone is a touchpad, and nothing is lost', (t) async {
    final r = make();
    const first = [MoveInput(1, 0), MoveInput(2, 0), ButtonInput(MouseButton.left, down: true)];
    first.forEach(r.add);
    expect(sent, isEmpty);
    await t.pump(const Duration(milliseconds: 100));
    expect(sent, first);
    r.add(const ComboInput([4]));
    expect(sent, hasLength(4));
    expect(did, ['start touchpad']);
    // A held button is not let go behind the back of the person.
    await t.pump(const Duration(minutes: 2));
    expect(did, ['start touchpad']);
    r.add(const ButtonInput(MouseButton.left, down: false));
    r.dispose();
  });

  testWidgets('a role that is on already is enough', (t) async {
    set(RoleId.draw, RoleRun.on);
    make().add(const MediaInput(MediaKey.play));
    expect(sent, hasLength(1));
    expect(did, isEmpty);
  });

  testWidgets('without a computer nothing is kept for later', (t) async {
    linked = false;
    final r = make()..add(const MediaInput(MediaKey.play));
    await t.pump(const Duration(milliseconds: 100));
    linked = true;
    r.add(const ComboInput([5]));
    await t.pump(const Duration(milliseconds: 100));
    expect(sent.single, isA<ComboInput>());
    expect(did, ['start media', 'start keyboard']);
    r.dispose();
  });
}
