import 'package:clock/clock.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/property.dart';
import 'package:hearth_app/features/devices/detail/details_card.dart';
import 'package:hearth_app/features/devices/detail/smart_switch_overview.dart';
import 'package:hearth_app/features/devices/detail/status_card.dart';
import 'package:hearth_app/features/devices/detail/value_row.dart';
import 'package:hearth_app/theme/hearth_theme.dart';
import 'package:material_ui/material_ui.dart';

final now = DateTime.utc(2026, 12, 2, 20);

/// [channels] maps each channel's property name to whether it is on and when it last changed.
Device smartSwitchWith({
  Map<String, (bool, DateTime?)> channels = const {},
  bool disconnected = false,
}) => Device(
  id: 'switch-1',
  integrationId: 'hue',
  type: .smartSwitch,
  manufacturer: 'Shelly Europe Ltd.',
  modelId: 'S3SW-002P16EU',
  productName: 'Shelly 2PM Gen3',
  name: 'Garden switch',
  claimable: true,
  properties: {
    for (final MapEntry(key: name, value: (isOn, changedAt)) in channels.entries)
      name: BooleanProperty(
        name: name,
        type: .on,
        readonly: false,
        changedAt: changedAt,
        value: isOn,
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
        home: Scaffold(body: SmartSwitchOverview(device: device)),
      ),
    ),
  );

  List<(String, String)> rows(WidgetTester tester) => [
    for (final row in tester.widgetList<ValueRow>(find.byType(ValueRow))) (row.label, row.value),
  ];

  bool isLit(WidgetTester tester) => tester.widget<StatusCard>(find.byType(StatusCard)).lit;

  group('SmartSwitchOverview', () {
    testWidgets('shows a single channel switch that is on, lit', (tester) async {
      await pumpOverview(
        tester,
        smartSwitchWith(channels: {'switch0': (true, now.subtract(const Duration(minutes: 2)))}),
      );

      expect(find.text('On'), findsOneWidget);
      expect(find.text('Turned on 2 min ago'), findsOneWidget);
      expect(find.byIcon(Icons.toggle_on_outlined), findsOneWidget);
      expect(isLit(tester), isTrue);
    });

    testWidgets('shows a single channel switch that is off, unlit', (tester) async {
      await pumpOverview(
        tester,
        smartSwitchWith(channels: {'switch0': (false, now.subtract(const Duration(hours: 3)))}),
      );

      expect(find.text('Off'), findsOneWidget);
      expect(find.text('Turned off 3 hr ago'), findsOneWidget);
      expect(find.byIcon(Icons.toggle_off_outlined), findsOneWidget);
      expect(isLit(tester), isFalse);
    });

    testWidgets('shows no subtitle until a channel has changed', (tester) async {
      await pumpOverview(tester, smartSwitchWith(channels: {'switch0': (false, null)}));

      expect(find.text('Off'), findsOneWidget);
      expect(find.textContaining('ago'), findsNothing);
    });

    testWidgets('shows no details card for a single channel switch', (tester) async {
      await pumpOverview(tester, smartSwitchWith(channels: {'switch0': (true, null)}));

      expect(find.byType(DetailsCard), findsNothing);
    });

    testWidgets('shows how many channels are on and which changed last', (tester) async {
      await pumpOverview(
        tester,
        smartSwitchWith(
          channels: {
            'switch0': (true, now.subtract(const Duration(hours: 3))),
            'switch1': (false, now.subtract(const Duration(minutes: 5))),
          },
        ),
      );

      expect(find.text('1 of 2 on'), findsOneWidget);
      expect(find.text('Channel 2 turned off 5 min ago'), findsOneWidget);
      expect(isLit(tester), isTrue);
    });

    testWidgets('shows a multi channel switch as on when all channels are on', (tester) async {
      await pumpOverview(
        tester,
        smartSwitchWith(channels: {'switch0': (true, null), 'switch1': (true, null)}),
      );

      expect(
        find.descendant(of: find.byType(StatusCard), matching: find.text('On')),
        findsOneWidget,
      );
    });

    testWidgets('lists the channels in natural order, counted from 1', (tester) async {
      await pumpOverview(
        tester,
        smartSwitchWith(
          channels: {'switch10': (true, null), 'switch2': (false, null), 'switch0': (true, null)},
        ),
      );

      expect(rows(tester), [('Channel 1', 'On'), ('Channel 2', 'Off'), ('Channel 3', 'On')]);
    });

    testWidgets('shows an unreachable switch as unknown and unlit, without stale readings', (
      tester,
    ) async {
      await pumpOverview(
        tester,
        smartSwitchWith(
          channels: {'switch0': (true, now), 'switch1': (true, now)},
          disconnected: true,
        ),
      );

      expect(find.text('Unknown'), findsOneWidget);
      expect(find.textContaining('turned'), findsNothing);
      expect(find.byType(DetailsCard), findsNothing);
      expect(find.byIcon(Icons.toggle_off_outlined), findsOneWidget);
      expect(isLit(tester), isFalse);
    });
  });
}
