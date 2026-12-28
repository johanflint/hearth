import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/integration.dart';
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

Gateway gateway(String id, String name) => Gateway(
  id: id,
  name: name,
  manufacturer: 'Signify',
  modelId: 'BSB002',
  productName: 'Hue Bridge',
);

Integration hue({List<Gateway> gateways = const []}) =>
    Integration(id: 'hue', name: 'Philips Hue', gateways: gateways);

void main() {
  Future<void> pumpTab(WidgetTester tester, Device device, {Integration? integration}) =>
      tester.pumpWidget(
        MaterialApp(
          theme: hearthTheme(.light),
          home: Scaffold(
            body: SingleChildScrollView(
              child: IntegrationTab(device: device, integration: integration),
            ),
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

  Finder resource(String text) => find.text(text, findRichText: true);

  group('IntegrationTab', () {
    testWidgets('shows where the device comes from', (tester) async {
      await pumpTab(tester, device(), integration: hue());

      expect(rows(tester), [
        ('Integration', 'Philips Hue'),
        ('Manufacturer', 'Signify'),
        ('Model', 'LCA001'),
        ('Product', 'Hue color lamp'),
        ('Device ID', 'device-1'),
      ]);
    });

    testWidgets('shows the integration id when the server does not send it', (tester) async {
      await pumpTab(tester, device());

      expect(rows(tester).first, ('Integration', 'hue'));
    });

    testWidgets('shows a dash for a device without an integration', (tester) async {
      await pumpTab(tester, device(integrationId: null));

      expect(rows(tester).first, ('Integration', '—'));
    });

    testWidgets('nests the device under the gateways of its integration', (tester) async {
      await pumpTab(
        tester,
        device(),
        integration: hue(
          gateways: [
            gateway('bridge-1', 'Living room bridge'),
            gateway('bridge-2', 'Attic bridge'),
          ],
        ),
      );

      expect(find.text('Resource hierarchy'), findsOneWidget);
      expect(resource('gateway bridge-1'), findsOneWidget);
      expect(resource('gateway bridge-2'), findsOneWidget);
      expect(resource('└ device Desk lamp'), findsOneWidget);
    });

    testWidgets('hides the hierarchy for an integration without gateways', (tester) async {
      await pumpTab(tester, device(), integration: hue());

      expect(find.text('Resource hierarchy'), findsNothing);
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
