import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yfph/app/duties.dart';
import 'package:yfph/core/fake_core.dart';

import '../support/pump.dart';

void main() {
  testWidgets('an alert that arrives twice is told once', (t) async {
    final told = <String>[];
    const phone = MethodChannel('yfph/phone');
    t.binding.defaultBinaryMessenger.setMockMethodCallHandler(phone, (c) async {
      if (c.method == 'nudge') told.add('${(c.arguments as Map)['text']}');
      return null;
    });
    addTearDown(() => t.binding.defaultBinaryMessenger.setMockMethodCallHandler(phone, null));
    final core = FakeCore(start: FakeCore.connected(), delay: Duration.zero);
    addTearDown(core.dispose);
    final messenger = GlobalKey<ScaffoldMessengerState>();
    await pumpScreen(
      t,
      ScaffoldMessenger(
        key: messenger,
        child: Scaffold(
          body: Duties(messenger: messenger, child: const SizedBox.expand()),
        ),
      ),
      core: core,
    );
    void alert(String id, String what) =>
        core.say('watch.alert', {'id': id, 'phone': 'old', 'name': 'Nursery', 'what': what});
    alert('1', 'Crying');
    alert('1', 'Crying');
    alert('2', 'Moved around');
    await t.pump(const Duration(milliseconds: 100));
    expect(told, ['Crying', 'Moved around']);
    expect(find.text('Nursery: Moved around'), findsOneWidget);
    await t.pumpAndSettle(const Duration(seconds: 9));
  });
}
