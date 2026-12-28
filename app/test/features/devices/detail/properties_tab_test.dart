import 'package:clock/clock.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/property.dart';
import 'package:hearth_app/features/devices/detail/properties_tab.dart';
import 'package:hearth_app/theme/hearth_theme.dart';
import 'package:material_ui/material_ui.dart' hide ColorProperty;

final now = DateTime.utc(2026, 12, 2, 20);

Device deviceWith(List<Property> properties) => Device(
  id: 'device-1',
  integrationId: 'hue',
  type: .unknown,
  manufacturer: 'Signify',
  modelId: 'LCA001',
  productName: 'Hue product',
  name: 'Desk lamp',
  claimable: false,
  properties: {for (final property in properties) property.name: property},
);

BooleanProperty booleanNamed(String name, {bool readonly = true}) =>
    BooleanProperty(name: name, type: .presence, readonly: readonly, value: false);

void main() {
  Future<void> pumpTab(WidgetTester tester, Device device) => withClock(
    Clock.fixed(now),
    () => tester.pumpWidget(
      MaterialApp(
        theme: hearthTheme(.light),
        home: Scaffold(
          body: SingleChildScrollView(child: PropertiesTab(device: device)),
        ),
      ),
    ),
  );

  List<String> names(WidgetTester tester) => [
    for (final tile in tester.widgetList<ListTile>(find.byType(ListTile)))
      (tile.title! as Text).data!,
  ];

  group('PropertiesTab', () {
    testWidgets('sorts the properties naturally by name', (tester) async {
      await pumpTab(
        tester,
        deviceWith([
          for (final name in ['presenceZone210', 'on', 'presenceZone201']) booleanNamed(name),
        ]),
      );

      expect(names(tester), ['on', 'presenceZone201', 'presenceZone210']);
    });

    testWidgets('shows the writable properties above the read-only ones', (tester) async {
      await pumpTab(
        tester,
        deviceWith([
          booleanNamed('motion'),
          booleanNamed('on', readonly: false),
          booleanNamed('connectivity'),
        ]),
      );

      expect(names(tester), ['on', 'connectivity', 'motion']);
      expect(
        tester.getTopLeft(find.text('Writable')).dy,
        lessThan(tester.getTopLeft(find.text('Read-only')).dy),
      );
    });

    testWidgets('hides a section without properties', (tester) async {
      await pumpTab(tester, deviceWith([booleanNamed('motion')]));

      expect(find.text('Read-only'), findsOneWidget);
      expect(find.text('Writable'), findsNothing);
    });

    testWidgets('shows the kind of each property', (tester) async {
      await pumpTab(
        tester,
        deviceWith([
          booleanNamed('on'),
          const ColorProperty(name: 'color', type: .color, readonly: false, x: 0.4573, y: 0.41),
          DateTimeProperty(
            name: 'motionLastChanged',
            type: .motionLastChanged,
            readonly: true,
            value: now,
          ),
          const EnumValueProperty(
            name: 'contact',
            type: .contactSensor,
            readonly: true,
            value: 'open',
            allowedValues: ['open', 'closed'],
          ),
          const NumberProperty(
            name: 'temperature',
            type: .temperature,
            readonly: true,
            unit: .degreesCelsius,
            value: 20.5,
          ),
        ]),
      );

      for (final kind in ['Boolean', 'Color', 'Date and time', 'Enum', 'Number']) {
        expect(find.text(kind), findsOneWidget);
      }
    });

    testWidgets('shows a number with its unit, rounded to two decimals', (tester) async {
      await pumpTab(
        tester,
        deviceWith([
          const NumberProperty(
            name: 'illuminance',
            type: .illuminance,
            readonly: true,
            unit: .lux,
            value: 10.139113857366794,
          ),
          const NumberProperty(
            name: 'brightness',
            type: .brightness,
            readonly: false,
            unit: .percentage,
            value: 72,
          ),
        ]),
      );

      expect(find.text('10.14 lx'), findsOneWidget);
      expect(find.text('72%'), findsOneWidget);
    });

    testWidgets('shows the values of the other kinds', (tester) async {
      await pumpTab(
        tester,
        deviceWith([
          const BooleanProperty(name: 'on', type: .on, readonly: false, value: true),
          const EnumValueProperty(
            name: 'contact',
            type: .contactSensor,
            readonly: true,
            value: 'open',
            allowedValues: ['open', 'closed'],
          ),
          DateTimeProperty(
            name: 'motionLastChanged',
            type: .motionLastChanged,
            readonly: true,
            value: now.subtract(const Duration(hours: 2)),
          ),
          const ColorProperty(name: 'color', type: .color, readonly: false, x: 0.4573, y: 0.41),
        ]),
      );

      expect(find.text('true'), findsOneWidget);
      expect(find.text('open'), findsOneWidget);
      expect(find.text('2 hr ago'), findsOneWidget);
      expect(find.text('0.457, 0.410'), findsOneWidget);
    });

    testWidgets('shows a dash for a value the device has not reported', (tester) async {
      await pumpTab(
        tester,
        deviceWith([
          const NumberProperty(
            name: 'temperature',
            type: .temperature,
            readonly: true,
            unit: .degreesCelsius,
            value: null,
          ),
          const EnumValueProperty(
            name: 'contact',
            type: .contactSensor,
            readonly: true,
            value: null,
            allowedValues: ['open', 'closed'],
          ),
          const DateTimeProperty(
            name: 'motionLastChanged',
            type: .motionLastChanged,
            readonly: true,
            value: null,
          ),
        ]),
      );

      expect(find.text('—'), findsNWidgets(3));
    });

    testWidgets('shows an empty state for a device without properties', (tester) async {
      await pumpTab(tester, deviceWith([]));

      expect(find.text('No properties'), findsOneWidget);
      expect(find.byType(ListTile), findsNothing);
    });
  });
}
