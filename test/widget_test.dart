import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:yfph/app/app.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/fake_core.dart';

void main() {
  testWidgets('YfphApp launches on FakeCore without errors', (tester) async {
    final core = FakeCore(delay: Duration.zero);
    addTearDown(core.dispose);
    await tester.pumpWidget(
      ProviderScope(overrides: [coreProvider.overrideWithValue(core)], child: const YfphApp()),
    );
    await tester.pump();
    expect(tester.takeException(), isNull);
    expect(find.text('What should this phone be?'), findsOneWidget);
  });
}
