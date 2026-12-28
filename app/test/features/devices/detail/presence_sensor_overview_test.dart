import 'package:clock/clock.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/property.dart';
import 'package:hearth_app/features/devices/detail/details_card.dart';
import 'package:hearth_app/features/devices/detail/presence_sensor_overview.dart';
import 'package:hearth_app/features/devices/detail/status_card.dart';
import 'package:hearth_app/features/devices/detail/value_row.dart';
import 'package:hearth_app/theme/hearth_theme.dart';
import 'package:material_ui/material_ui.dart';

final now = DateTime.utc(2026, 12, 2, 20);

/// [zones] maps each zone's property name to whether it is occupied and when it last changed.
Device presenceSensorWith({
  Map<String, (bool, DateTime?)> zones = const {},
  bool disconnected = false,
}) => Device(
  id: 'presence-1',
  integrationId: 'hue',
  type: .presenceSensor,
  manufacturer: 'Shelly Europe Ltd.',
  modelId: 'S4SN-0U61X',
  productName: 'Shelly Presence G4',
  name: 'Living room presence',
  claimable: true,
  properties: {
    for (final MapEntry(key: name, value: (isOccupied, changedAt)) in zones.entries)
      name: BooleanProperty(
        name: name,
        type: .presence,
        readonly: true,
        changedAt: changedAt,
        value: isOccupied,
      ),
    if (disconnected)
      'connectivity': const EnumValueProperty(
        name: 'connectivity',
        type: .connectivity,
        readonly: true,
        value: 'disconnected',
        allowedValues: ['connected', 'issues', 'disconnected', 'unknown'],
      ),
  },
);

void main() {
  Future<void> pumpOverview(WidgetTester tester, Device device) => withClock(
    Clock.fixed(now),
    () => tester.pumpWidget(
      MaterialApp(
        theme: hearthTheme(.light),
        home: Scaffold(body: PresenceSensorOverview(device: device)),
      ),
    ),
  );

  List<(String, String)> rows(WidgetTester tester) => [
    for (final row in tester.widgetList<ValueRow>(find.byType(ValueRow))) (row.label, row.value),
  ];

  bool isLit(WidgetTester tester) => tester.widget<StatusCard>(find.byType(StatusCard)).lit;

  Finder statusText(String text) =>
      find.descendant(of: find.byType(StatusCard), matching: find.text(text));

  group('PresenceSensorOverview', () {
    testWidgets('shows a single zone with presence, lit', (tester) async {
      await pumpOverview(
        tester,
        presenceSensorWith(
          zones: {'presenceZone200': (true, now.subtract(const Duration(minutes: 2)))},
        ),
      );

      expect(find.text('Presence'), findsOneWidget);
      expect(find.text('Detected 2 min ago'), findsOneWidget);
      expect(isLit(tester), isTrue);
      expect(find.byType(DetailsCard), findsNothing);
    });

    testWidgets('shows a single zone without presence, unlit', (tester) async {
      await pumpOverview(
        tester,
        presenceSensorWith(
          zones: {'presenceZone200': (false, now.subtract(const Duration(hours: 3)))},
        ),
      );

      expect(find.text('No presence'), findsOneWidget);
      expect(find.text('Last presence 3 hr ago'), findsOneWidget);
      expect(isLit(tester), isFalse);
    });

    testWidgets('shows no subtitle until a zone has changed', (tester) async {
      await pumpOverview(tester, presenceSensorWith(zones: {'presenceZone200': (true, null)}));

      expect(find.text('Presence'), findsOneWidget);
      expect(find.textContaining('ago'), findsNothing);
    });

    testWidgets('shows presence when any zone has presence, lit, and which changed last', (
      tester,
    ) async {
      await pumpOverview(
        tester,
        presenceSensorWith(
          zones: {
            'presenceZone200': (true, now.subtract(const Duration(hours: 3))),
            'presenceZone201': (false, now.subtract(const Duration(minutes: 5))),
          },
        ),
      );

      expect(statusText('Presence'), findsOneWidget);
      expect(find.text('Zone 2 cleared 5 min ago'), findsOneWidget);
      expect(isLit(tester), isTrue);
    });

    testWidgets('names the zone that last detected presence', (tester) async {
      await pumpOverview(
        tester,
        presenceSensorWith(
          zones: {
            'presenceZone200': (true, now.subtract(const Duration(minutes: 1))),
            'presenceZone201': (false, now.subtract(const Duration(hours: 3))),
          },
        ),
      );

      expect(find.text('Zone 1 detected 1 min ago'), findsOneWidget);
    });

    testWidgets('shows no presence when no zone has presence', (tester) async {
      await pumpOverview(
        tester,
        presenceSensorWith(
          zones: {'presenceZone200': (false, null), 'presenceZone201': (false, null)},
        ),
      );

      expect(statusText('No presence'), findsOneWidget);
    });

    testWidgets('lists the zones in natural order, counted from 1', (tester) async {
      await pumpOverview(
        tester,
        presenceSensorWith(
          zones: {
            'presenceZone210': (true, null),
            'presenceZone202': (false, null),
            'presenceZone200': (true, null),
          },
        ),
      );

      expect(rows(tester), [
        ('Zone 1', 'Presence'),
        ('Zone 2', 'No presence'),
        ('Zone 3', 'Presence'),
      ]);
    });

    testWidgets('shows an unreachable sensor as unknown and unlit, without stale readings', (
      tester,
    ) async {
      await pumpOverview(
        tester,
        presenceSensorWith(
          zones: {'presenceZone200': (true, now), 'presenceZone201': (true, now)},
          disconnected: true,
        ),
      );

      expect(find.text('Unknown'), findsOneWidget);
      expect(find.textContaining('ago'), findsNothing);
      expect(find.byType(DetailsCard), findsNothing);
      expect(isLit(tester), isFalse);
    });
  });
}
