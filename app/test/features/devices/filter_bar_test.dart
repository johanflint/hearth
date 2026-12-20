import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/features/devices/filter_bar.dart';
import 'package:hearth_app/theme/hearth_theme.dart';
import 'package:material_ui/material_ui.dart';

enum Fruit { apple, pear, plum }

void main() {
  Future<void> pumpBar(
    WidgetTester tester, {
    List<Fruit> filters = Fruit.values,
    Map<Fruit, int> counts = const {.apple: 3, .pear: 1, .plum: 2},
    Fruit selected = .apple,
    ValueChanged<Fruit>? onSelected,
  }) => tester.pumpWidget(
    MaterialApp(
      theme: hearthTheme(.light),
      home: Scaffold(
        body: FilterBar(
          filters: filters,
          counts: counts,
          selected: selected,
          label: (fruit) => fruit.name.toUpperCase(),
          onSelected: onSelected ?? (_) {},
        ),
      ),
    ),
  );

  bool isSelected(WidgetTester tester, String label) => tester
      .widget<ChoiceChip>(
        find.ancestor(of: find.textContaining(label), matching: find.byType(ChoiceChip)),
      )
      .selected;

  group('FilterBar', () {
    testWidgets('shows only the given filters, in order, with their label and count', (
      tester,
    ) async {
      await pumpBar(tester, filters: [.plum, .apple]);

      final plum = find.text('PLUM 2', findRichText: true);
      final apple = find.text('APPLE 3', findRichText: true);
      expect(plum, findsOneWidget);
      expect(apple, findsOneWidget);
      expect(find.textContaining('PEAR'), findsNothing);
      expect(tester.getTopLeft(plum).dx, lessThan(tester.getTopLeft(apple).dx));
    });

    testWidgets('counts a filter without a count as zero', (tester) async {
      await pumpBar(tester, counts: const {.apple: 3});

      expect(find.text('PEAR 0', findRichText: true), findsOneWidget);
    });

    testWidgets('selects only the selected filter', (tester) async {
      await pumpBar(tester, selected: .pear);

      expect(isSelected(tester, 'PEAR'), isTrue);
      expect(isSelected(tester, 'APPLE'), isFalse);
      expect(isSelected(tester, 'PLUM'), isFalse);
    });

    testWidgets('passes the tapped filter on', (tester) async {
      final tapped = <Fruit>[];
      await pumpBar(tester, onSelected: tapped.add);

      await tester.tap(find.textContaining('PLUM'));

      expect(tapped, [Fruit.plum]);
    });
  });
}
