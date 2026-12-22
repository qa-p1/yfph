import 'package:flutter_test/flutter_test.dart';
import 'package:yfph/main.dart';

void main() {
  testWidgets('bootstrap app shows wordmark and runtime version', (tester) async {
    await tester.pumpWidget(const YfphBootstrapApp(versionLabel: 'yfph-engine 1.0.0'));
    expect(find.text('yfph'), findsOneWidget);
    expect(find.text('yfph-engine 1.0.0'), findsOneWidget);
  });
}
