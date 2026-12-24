import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/features/devices/detail/integration_tab.dart';
import 'package:hearth_app/theme/hearth_theme.dart';
import 'package:material_ui/material_ui.dart';

Device device({String? integrationId = 'hue', String productName = 'Hue color lamp'}) => Device(
  id: 'device-1',
  integrationId: integrationId,
  type: .light,
  manufacturer: 'Signify',
  modelId: 'LCA001',
  productName: productName,
  name: 'Desk lamp',
  claimable: false,
  properties: const {},
);

void main() {
  Future<void> pumpTab(WidgetTester tester, Device device) => tester.pumpWidget(
    MaterialApp(
      theme: hearthTheme(.light),
      home: Scaffold(
        body: SingleChildScrollView(child: IntegrationTab(device: device)),
      ),
    ),
  );

  List<(String, String)> rows(WidgetTester tester) => [
    for (final tile in tester.widgetList<ListTile>(find.byType(ListTile)))
      (
        (tile.title! as Text).data!,
        tester
            .widget<Text>(
              find.descendant(of: find.byWidget(tile.trailing!), matching: find.byType(Text)),
            )
            .data!,
      ),
  ];

  group('IntegrationTab', () {
    testWidgets('shows where the device comes from', (tester) async {
      await pumpTab(tester, device());

      expect(rows(tester), [
        ('Integration', 'hue'),
        ('Manufacturer', 'Signify'),
        ('Model', 'LCA001'),
        ('Product', 'Hue color lamp'),
      ]);
    });

    testWidgets('shows a dash for a device without an integration', (tester) async {
      await pumpTab(tester, device(integrationId: null));

      expect(rows(tester).first, ('Integration', '—'));
    });

    testWidgets('fits a long product name on a narrow phone', (tester) async {
      tester.view.physicalSize = const Size(320, 640);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);

      await pumpTab(tester, device(productName: 'Hue white and color ambiance Go portable light'));

      expect(tester.takeException(), isNull);
    });
  });
}
