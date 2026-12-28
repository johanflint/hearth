import 'package:clock/clock.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/domain/claim.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/integration.dart';
import 'package:hearth_app/domain/property.dart';
import 'package:hearth_app/features/devices/detail/integration_tab.dart';
import 'package:hearth_app/theme/hearth_colors.dart';
import 'package:hearth_app/theme/hearth_theme.dart';
import 'package:hearth_app/widgets/section.dart';
import 'package:material_ui/material_ui.dart';

final now = DateTime.utc(2026, 12, 7, 21);

Device device({
  String? integrationId = 'hue',
  String productName = 'Hue color lamp',
  String? connectivity,
  double? batteryLevel,
  DateTime? lastSeen,
  bool claimable = false,
  Claim? claim,
}) => Device(
  id: 'device-1',
  integrationId: integrationId,
  type: .light,
  manufacturer: 'Signify',
  modelId: 'LCA001',
  productName: productName,
  name: 'Desk lamp',
  claimable: claimable,
  properties: {
    if (connectivity != null)
      'connectivity': EnumValueProperty(
        name: 'connectivity',
        type: .connectivity,
        readonly: true,
        value: connectivity,
        allowedValues: const ['connected', 'issues', 'disconnected', 'unknown'],
      ),
    if (batteryLevel != null)
      'batteryLevel': NumberProperty(
        name: 'batteryLevel',
        type: .batteryLevel,
        readonly: true,
        unit: .percentage,
        value: batteryLevel,
      ),
  },
  lastSeen: lastSeen,
  claim: claim,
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
  Future<void> pumpTab(WidgetTester tester, Device device, {Integration? integration}) => withClock(
    Clock.fixed(now),
    () => tester.pumpWidget(
      MaterialApp(
        theme: hearthTheme(.light),
        home: Scaffold(
          body: SingleChildScrollView(
            child: IntegrationTab(device: device, integration: integration),
          ),
        ),
      ),
    ),
  );

  /// The title and value of each row in [card].
  List<(String, String)> rows(WidgetTester tester, Finder card) => [
    for (final tile in tester.widgetList<ListTile>(
      find.descendant(of: card, matching: find.byType(ListTile)),
    ))
      (
        (tile.title! as Text).data!,
        tester
            .widget<Text>(
              find.descendant(of: find.byWidget(tile.trailing!), matching: find.byType(Text)),
            )
            .data!,
      ),
  ];

  final info = find.byType(Card).first;
  final diagnostics = find.descendant(
    of: find.widgetWithText(Section, 'Diagnostics'),
    matching: find.byType(Card),
  );

  Finder resource(String text) => find.text(text, findRichText: true);

  group('IntegrationTab', () {
    testWidgets('shows where the device comes from', (tester) async {
      await pumpTab(tester, device(), integration: hue());

      expect(rows(tester, info), [
        ('Integration', 'Philips Hue'),
        ('Manufacturer', 'Signify'),
        ('Model', 'LCA001'),
        ('Product', 'Hue color lamp'),
        ('Device ID', 'device-1'),
      ]);
    });

    testWidgets('shows the integration id when the server does not send it', (tester) async {
      await pumpTab(tester, device());

      expect(rows(tester, info).first, ('Integration', 'hue'));
    });

    testWidgets('shows a dash for a device without an integration', (tester) async {
      await pumpTab(tester, device(integrationId: null));

      expect(rows(tester, info).first, ('Integration', '—'));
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

    testWidgets('shows the diagnostics of the device', (tester) async {
      await pumpTab(
        tester,
        device(
          connectivity: 'connected',
          lastSeen: now.subtract(const Duration(minutes: 5)),
          batteryLevel: 56,
        ),
      );

      expect(rows(tester, diagnostics), [
        ('Connectivity', 'Connected'),
        ('Last communication', '5 min ago'),
        ('Battery', '56%'),
      ]);
    });

    testWidgets('colours the connectivity by its state', (tester) async {
      await pumpTab(tester, device(connectivity: 'connected'));

      final colors = hearthTheme(.light).extension<HearthColors>()!;
      expect(tester.widget<Text>(find.text('Connected')).style?.color, colors.success);
    });

    testWidgets('leaves out what a device does not report', (tester) async {
      await pumpTab(tester, device());

      expect(rows(tester, diagnostics), [('Connectivity', 'Unknown')]);
    });

    testWidgets('shows who holds the claim and since when', (tester) async {
      final claim = Claim(
        origin: const ExternalClaimOrigin(),
        claimedAt: now.subtract(const Duration(minutes: 5)),
      );
      await pumpTab(tester, device(claimable: true, claim: claim));

      expect(rows(tester, diagnostics).last, ('Claim', 'Manual · 5 min ago'));
    });

    testWidgets('colours a held claim as a warning', (tester) async {
      final claim = Claim(origin: const ExternalClaimOrigin(), claimedAt: now);
      await pumpTab(tester, device(claimable: true, claim: claim));

      final colors = hearthTheme(.light).extension<HearthColors>()!;
      expect(tester.widget<Text>(find.text('Manual · just now')).style?.color, colors.warning);
    });

    testWidgets('shows no claim for a claimable device nobody holds', (tester) async {
      await pumpTab(tester, device(claimable: true));

      expect(rows(tester, diagnostics).last, ('Claim', 'None'));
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
