import 'package:clock/clock.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/property.dart';
import 'package:hearth_app/features/devices/detail/contact_sensor_overview.dart';
import 'package:hearth_app/features/devices/detail/details_card.dart';
import 'package:hearth_app/features/devices/detail/status_card.dart';
import 'package:hearth_app/theme/hearth_theme.dart';
import 'package:material_ui/material_ui.dart';

final now = DateTime.utc(2026, 12, 2, 20);

Device contactSensorWith({
  String? contact,
  DateTime? lastChanged,
  bool disconnected = false,
  bool? tampered,
  double? batteryLevel,
}) => Device(
  id: 'sensor-1',
  integrationId: 'hue',
  type: .contactSensor,
  manufacturer: 'Signify',
  modelId: 'SOC001',
  productName: 'Hue secure contact sensor',
  name: 'Front door',
  claimable: false,
  properties: {
    if (contact != null)
      'contactSensor': EnumValueProperty(
        name: 'contactSensor',
        type: .contactSensor,
        readonly: true,
        value: contact,
        allowedValues: const ['open', 'closed'],
      ),
    if (lastChanged != null)
      'contactSensorLastChanged': DateTimeProperty(
        name: 'contactSensorLastChanged',
        type: .contactSensorLastChanged,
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
    if (tampered != null)
      'tampered': BooleanProperty(
        name: 'tampered',
        type: .tampered,
        readonly: true,
        value: tampered,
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
        home: Scaffold(body: ContactSensorOverview(device: device)),
      ),
    ),
  );

  bool isLit(WidgetTester tester) => tester.widget<StatusCard>(find.byType(StatusCard)).lit;

  group('ContactSensorOverview', () {
    testWidgets('shows open and when it was opened, lit', (tester) async {
      await pumpOverview(
        tester,
        contactSensorWith(contact: 'open', lastChanged: now.subtract(const Duration(minutes: 2))),
      );

      expect(find.text('Open'), findsOneWidget);
      expect(find.text('Opened 2 min ago'), findsOneWidget);
      expect(isLit(tester), isTrue);
    });

    testWidgets('shows closed and when it was closed, unlit', (tester) async {
      await pumpOverview(
        tester,
        contactSensorWith(contact: 'closed', lastChanged: now.subtract(const Duration(hours: 3))),
      );

      expect(find.text('Closed'), findsOneWidget);
      expect(find.text('Closed 3 hr ago'), findsOneWidget);
      expect(isLit(tester), isFalse);
    });

    testWidgets('shows no subtitle until the contact has changed', (tester) async {
      await pumpOverview(tester, contactSensorWith(contact: 'closed'));

      expect(find.text('Closed'), findsOneWidget);
      expect(find.textContaining('ago'), findsNothing);
    });

    testWidgets('shows no reading for a sensor that has not reported contact', (tester) async {
      await pumpOverview(tester, contactSensorWith());

      expect(find.text('No reading'), findsOneWidget);
    });

    testWidgets('shows no reading for an unrecognised contact value', (tester) async {
      await pumpOverview(tester, contactSensorWith(contact: 'ajar', lastChanged: now));

      expect(find.text('No reading'), findsOneWidget);
      expect(find.textContaining('ago'), findsNothing);
    });

    testWidgets('shows the tamper state and battery level', (tester) async {
      await pumpOverview(
        tester,
        contactSensorWith(contact: 'closed', tampered: false, batteryLevel: 87),
      );

      expect(find.text('Tampered'), findsOneWidget);
      expect(find.text('No'), findsOneWidget);
      expect(find.text('87%'), findsOneWidget);
    });

    testWidgets('shows a tampered sensor', (tester) async {
      await pumpOverview(tester, contactSensorWith(contact: 'closed', tampered: true));

      expect(find.text('Yes'), findsOneWidget);
    });

    testWidgets('shows no details card for a sensor without readings', (tester) async {
      await pumpOverview(tester, contactSensorWith(contact: 'closed'));

      expect(find.byType(DetailsCard), findsNothing);
    });

    testWidgets('shows an unreachable sensor as unknown and unlit, without stale readings', (
      tester,
    ) async {
      await pumpOverview(
        tester,
        contactSensorWith(
          contact: 'open',
          lastChanged: now,
          disconnected: true,
          tampered: false,
          batteryLevel: 87,
        ),
      );

      expect(find.text('Unknown'), findsOneWidget);
      expect(find.textContaining('Opened'), findsNothing);
      expect(find.byType(DetailsCard), findsNothing);
      expect(isLit(tester), isFalse);
    });
  });
}
