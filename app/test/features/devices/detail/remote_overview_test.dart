import 'package:clock/clock.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/property.dart';
import 'package:hearth_app/features/devices/detail/details_card.dart';
import 'package:hearth_app/features/devices/detail/remote_overview.dart';
import 'package:hearth_app/features/devices/detail/value_row.dart';
import 'package:hearth_app/theme/hearth_theme.dart';
import 'package:material_ui/material_ui.dart';

final now = DateTime.utc(2026, 12, 2, 20);

/// [buttons] maps each button number to when it was last pressed.
Device remoteWith({
  Map<int, DateTime?> buttons = const {},
  bool disconnected = false,
  double? batteryLevel,
}) => Device(
  id: 'remote-1',
  integrationId: 'hue',
  type: .remote,
  manufacturer: 'Signify',
  modelId: 'RWL022',
  productName: 'Hue dimmer switch',
  name: 'Living room dimmer',
  claimable: false,
  properties: {
    for (final MapEntry(key: number, value: lastPressed) in buttons.entries) ...{
      'button$number': EnumValueProperty(
        name: 'button$number',
        type: .button,
        readonly: true,
        value: 'short_release',
        allowedValues: const ['initial_press', 'repeat', 'short_release', 'long_release'],
      ),
      'button${number}LastChanged': DateTimeProperty(
        name: 'button${number}LastChanged',
        type: .buttonLastChanged,
        readonly: true,
        value: lastPressed,
      ),
    },
    if (disconnected)
      'connectivity': const EnumValueProperty(
        name: 'connectivity',
        type: .connectivity,
        readonly: true,
        value: 'disconnected',
        allowedValues: ['connected', 'issues', 'disconnected', 'unknown'],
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
        home: Scaffold(body: RemoteOverview(device: device)),
      ),
    ),
  );

  List<(String, String)> rows(WidgetTester tester) => [
    for (final row in tester.widgetList<ValueRow>(find.byType(ValueRow))) (row.label, row.value),
  ];

  group('RemoteOverview', () {
    testWidgets('shows the button that was pressed last', (tester) async {
      await pumpOverview(
        tester,
        remoteWith(
          buttons: {
            1: now.subtract(const Duration(hours: 3)),
            2: now.subtract(const Duration(minutes: 2)),
          },
        ),
      );

      expect(find.text('Used'), findsOneWidget);
      expect(find.text('Button 2 pressed 2 min ago'), findsOneWidget);
    });

    testWidgets('shows a remote whose buttons were never pressed as never used', (tester) async {
      await pumpOverview(tester, remoteWith(buttons: {1: null, 2: null}));

      expect(find.text('Never used'), findsOneWidget);
      expect(find.textContaining('pressed'), findsNothing);
    });

    testWidgets('lists the buttons by number with when they were pressed', (tester) async {
      await pumpOverview(
        tester,
        remoteWith(
          buttons: {
            10: now.subtract(const Duration(days: 1)),
            2: now.subtract(const Duration(minutes: 5)),
            1: null,
          },
          batteryLevel: 87,
        ),
      );

      expect(rows(tester), [
        ('Button 1', 'Never'),
        ('Button 2', '5 min ago'),
        ('Button 10', '1 day ago'),
        ('Battery', '87%'),
      ]);
    });

    testWidgets('shows no details card for a remote without buttons or battery', (tester) async {
      await pumpOverview(tester, remoteWith());

      expect(find.text('Never used'), findsOneWidget);
      expect(find.byType(DetailsCard), findsNothing);
    });

    testWidgets('shows an unreachable remote as unknown, without stale readings', (tester) async {
      await pumpOverview(
        tester,
        remoteWith(buttons: {1: now}, disconnected: true, batteryLevel: 87),
      );

      expect(find.text('Unknown'), findsOneWidget);
      expect(find.textContaining('pressed'), findsNothing);
      expect(find.byType(DetailsCard), findsNothing);
    });
  });
}
