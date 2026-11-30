import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/home_page.dart';
import 'package:hearth_app/main.dart';
import 'package:hearth_app/widgets/hearth_wordmark.dart';
import 'package:material_ui/material_ui.dart';

void main() {
  testWidgets('shows the wordmark in the app bar of the home page', (tester) async {
    await tester.pumpWidget(const App());

    expect(find.byType(HomePage), findsOneWidget);
    expect(
      find.descendant(of: find.byType(AppBar), matching: find.byType(HearthWordmark)),
      findsOneWidget,
    );
    expect(find.text('hearth'), findsOneWidget);
  });

  testWidgets('follows the system brightness', (tester) async {
    addTearDown(tester.platformDispatcher.clearPlatformBrightnessTestValue);

    tester.platformDispatcher.platformBrightnessTestValue = Brightness.dark;
    await tester.pumpWidget(const App());
    expect(Theme.of(tester.element(find.byType(HomePage))).brightness, Brightness.dark);

    tester.platformDispatcher.platformBrightnessTestValue = Brightness.light;
    await tester.pumpAndSettle(); // The theme change is animated
    expect(Theme.of(tester.element(find.byType(HomePage))).brightness, Brightness.light);
  });
}
