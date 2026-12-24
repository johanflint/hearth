import 'package:clock/clock.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/property.dart';
import 'package:hearth_app/features/devices/detail/details_card.dart';
import 'package:hearth_app/features/devices/detail/motion_sensor_overview.dart';
import 'package:hearth_app/features/devices/detail/status_card.dart';
import 'package:hearth_app/theme/hearth_theme.dart';
import 'package:material_ui/material_ui.dart';

final now = DateTime.utc(2026, 12, 2, 20);

Device motionSensorWith({
  bool? motion,
  DateTime? lastChanged,
  bool disconnected = false,
  double? temperature,
  double? illuminance,
  double? batteryLevel,
}) => Device(
  id: 'sensor-1',
  integrationId: 'hue',
  type: .motionSensor,
  manufacturer: 'Signify',
  modelId: 'SML001',
  productName: 'Hue motion sensor',
  name: 'Hallway sensor',
  claimable: false,
  properties: {
    if (motion != null)
      'motion': BooleanProperty(name: 'motion', type: .motion, readonly: true, value: motion),
    if (lastChanged != null)
      'motionLastChanged': DateTimeProperty(
        name: 'motionLastChanged',
        type: .motionLastChanged,
        readonly: true,
        value: lastChanged,
      ),
    if (disconnected)
      'connectivity': const EnumValueProperty(
        name: 'connectivity',
        type: .connectivity,
        readonly: true,
        value: 'disconnected',
        allowedValues: ['connected', 'issues', 'disconnected', 'unknown'],
      ),
    if (temperature != null)
      'temperature': NumberProperty(
        name: 'temperature',
        type: .temperature,
        readonly: true,
        unit: .degreesCelsius,
        value: temperature,
      ),
    if (illuminance != null)
      'illuminance': NumberProperty(
        name: 'illuminance',
        type: .illuminance,
        readonly: true,
        unit: .lux,
        value: illuminance,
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
);

void main() {
  Future<void> pumpOverview(WidgetTester tester, Device device) => withClock(
    Clock.fixed(now),
    () => tester.pumpWidget(
      MaterialApp(
        theme: hearthTheme(.light),
        home: Scaffold(body: MotionSensorOverview(device: device)),
      ),
    ),
  );

  bool isLit(WidgetTester tester) => tester.widget<StatusCard>(find.byType(StatusCard)).lit;

  group('MotionSensorOverview', () {
    testWidgets('shows motion and when it was detected, lit', (tester) async {
      await pumpOverview(
        tester,
        motionSensorWith(motion: true, lastChanged: now.subtract(const Duration(minutes: 2))),
      );

      expect(find.text('Motion'), findsOneWidget);
      expect(find.text('Detected 2 min ago'), findsOneWidget);
      expect(isLit(tester), isTrue);
    });

    testWidgets('shows no motion and when it was last seen, unlit', (tester) async {
      await pumpOverview(
        tester,
        motionSensorWith(motion: false, lastChanged: now.subtract(const Duration(hours: 3))),
      );

      expect(find.text('No motion'), findsOneWidget);
      expect(find.text('Last motion 3 hr ago'), findsOneWidget);
      expect(isLit(tester), isFalse);
    });

    testWidgets('shows no subtitle until motion has changed', (tester) async {
      await pumpOverview(tester, motionSensorWith(motion: false));

      expect(find.text('No motion'), findsOneWidget);
      expect(find.textContaining('ago'), findsNothing);
    });

    testWidgets('shows no reading for a sensor that has not reported motion', (tester) async {
      await pumpOverview(tester, motionSensorWith());

      expect(find.text('No reading'), findsOneWidget);
    });

    testWidgets('shows the readings with their units', (tester) async {
      await pumpOverview(
        tester,
        motionSensorWith(motion: false, temperature: 21.4, illuminance: 350, batteryLevel: 87),
      );

      expect(find.text('21°C'), findsOneWidget);
      expect(find.text('350 lx'), findsOneWidget);
      expect(find.text('87%'), findsOneWidget);
    });

    testWidgets('shows no details card for a sensor without readings', (tester) async {
      await pumpOverview(tester, motionSensorWith(motion: false));

      expect(find.byType(DetailsCard), findsNothing);
    });

    testWidgets('shows an unreachable sensor as unknown and unlit, without stale readings', (
      tester,
    ) async {
      await pumpOverview(
        tester,
        motionSensorWith(motion: true, lastChanged: now, disconnected: true, temperature: 21),
      );

      expect(find.text('Unknown'), findsOneWidget);
      expect(find.textContaining('Detected'), findsNothing);
      expect(find.byType(DetailsCard), findsNothing);
      expect(find.byIcon(Icons.directions_walk_outlined), findsOneWidget);
      expect(isLit(tester), isFalse);
    });
  });
}
