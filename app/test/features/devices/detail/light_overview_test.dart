import 'package:clock/clock.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/property.dart';
import 'package:hearth_app/features/devices/detail/details_card.dart';
import 'package:hearth_app/features/devices/detail/light_overview.dart';
import 'package:hearth_app/theme/hearth_theme.dart';
import 'package:material_ui/material_ui.dart' hide ColorProperty;

const warmWhiteXy = (x: 0.4599, y: 0.4106); // 2700 K
const redXy = (x: 0.675, y: 0.322);

final now = DateTime.utc(2026, 12, 2, 20);

Device lightWith({
  bool on = true,
  DateTime? changedAt,
  bool disconnected = false,
  double? brightness,
  double? kelvin,
  ({double x, double y})? xy,
}) => Device(
  id: 'light-1',
  integrationId: 'hue',
  type: .light,
  manufacturer: 'Signify',
  modelId: 'LCA001',
  productName: 'Hue color lamp',
  name: 'OmniGlow',
  claimable: false,
  properties: {
    'on': BooleanProperty(name: 'on', type: .on, readonly: false, changedAt: changedAt, value: on),
    if (disconnected)
      'connectivity': const EnumValueProperty(
        name: 'connectivity',
        type: .connectivity,
        readonly: true,
        value: 'disconnected',
        allowedValues: ['connected', 'issues', 'disconnected', 'unknown'],
      ),
    if (brightness != null)
      'brightness': NumberProperty(
        name: 'brightness',
        type: .brightness,
        readonly: false,
        unit: .percentage,
        value: brightness,
      ),
    if (kelvin != null)
      'colorTemperature': NumberProperty(
        name: 'colorTemperature',
        type: .colorTemperature,
        readonly: false,
        unit: .kelvin,
        value: kelvin,
      ),
    if (xy != null)
      'color': ColorProperty(name: 'color', type: .color, readonly: false, x: xy.x, y: xy.y),
  },
);

void main() {
  Future<void> pumpOverview(WidgetTester tester, Device device) => withClock(
    Clock.fixed(now),
    () => tester.pumpWidget(
      MaterialApp(
        theme: hearthTheme(.light),
        home: Scaffold(body: LightOverview(device: device)),
      ),
    ),
  );

  group('LightOverview', () {
    testWidgets('shows a light that is on with its details', (tester) async {
      await pumpOverview(
        tester,
        lightWith(brightness: 72, kelvin: 2700, changedAt: now.subtract(const Duration(hours: 2))),
      );

      expect(find.text('On'), findsOneWidget);
      expect(find.text('Turned on 2 hr ago'), findsOneWidget);
      expect(find.text('72%'), findsOneWidget);
      expect(find.text('2700 K'), findsOneWidget);
    });

    testWidgets('never shows 0% for a light that is on', (tester) async {
      await pumpOverview(tester, lightWith(brightness: 0.4));

      expect(find.text('1%'), findsOneWidget);
    });

    testWidgets('shows the colour instead of the temperature', (tester) async {
      await pumpOverview(tester, lightWith(kelvin: 2700, xy: redXy));

      expect(find.text('Color'), findsOneWidget);
      expect(find.text('Color temperature'), findsNothing);
    });

    testWidgets('shows the temperature while the light is white', (tester) async {
      await pumpOverview(tester, lightWith(kelvin: 2700, xy: warmWhiteXy));

      expect(find.text('Color'), findsNothing);
      expect(find.text('2700 K'), findsOneWidget);
    });

    testWidgets('shows no details for a light that is off', (tester) async {
      await pumpOverview(
        tester,
        lightWith(on: false, brightness: 72, changedAt: now.subtract(const Duration(minutes: 5))),
      );

      expect(find.text('Off'), findsOneWidget);
      expect(find.text('Turned off 5 min ago'), findsOneWidget);
      expect(find.byType(DetailsCard), findsNothing);
    });

    testWidgets('shows no details card for a light without details', (tester) async {
      await pumpOverview(tester, lightWith());

      expect(find.text('On'), findsOneWidget);
      expect(find.byType(DetailsCard), findsNothing);
    });

    testWidgets('shows an unreachable light as unknown', (tester) async {
      await pumpOverview(tester, lightWith(disconnected: true, brightness: 72, changedAt: now));

      expect(find.text('Unknown'), findsOneWidget);
      expect(find.textContaining('Turned'), findsNothing);
      expect(find.byType(DetailsCard), findsNothing);
    });

    testWidgets('shows no subtitle until the light has changed', (tester) async {
      await pumpOverview(tester, lightWith());

      expect(find.textContaining('Turned'), findsNothing);
    });
  });
}
