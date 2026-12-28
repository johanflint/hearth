import 'dart:async';

import 'package:clock/clock.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/core/event_log_repository.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/log_event.dart';
import 'package:hearth_app/domain/property.dart';
import 'package:hearth_app/domain/property_value.dart';
import 'package:hearth_app/features/devices/detail/event_log_filter.dart';
import 'package:hearth_app/features/devices/detail/events_tab.dart';
import 'package:hearth_app/features/devices/filter_bar.dart';
import 'package:hearth_app/features/devices/icon_tile.dart';
import 'package:hearth_app/theme/hearth_theme.dart';
import 'package:material_ui/material_ui.dart' hide ColorProperty;

final now = DateTime(2026, 12, 18, 15, 30);

const device = Device(
  id: 'light-1',
  integrationId: 'hue',
  type: .light,
  manufacturer: 'Signify',
  modelId: 'LCA001',
  productName: 'Hue color lamp',
  name: 'Desk lamp',
  claimable: false,
  properties: {
    'on': BooleanProperty(name: 'on', type: .on, readonly: false, value: true),
    'brightness': NumberProperty(
      name: 'brightness',
      type: .brightness,
      readonly: false,
      unit: .percentage,
      value: 80,
    ),
  },
);

PropertyChangedEvent changedNumber(
  String propertyName, {
  required double from,
  required double to,
}) => PropertyChangedEvent(
  id: 1,
  at: DateTime(2026, 12, 18, 9),
  deviceId: device.id,
  propertyName: propertyName,
  oldValue: NumberValue(from),
  newValue: NumberValue(to),
  initiatedBy: .external,
);

PropertyChangedEvent changed(int id, DateTime at, {bool? from, required bool to}) =>
    PropertyChangedEvent(
      id: id,
      at: at,
      deviceId: device.id,
      propertyName: 'on',
      oldValue: from == null ? null : BooleanValue(from),
      newValue: BooleanValue(to),
      initiatedBy: .external,
    );

CommandFailedEvent commandFailed(int id, DateTime at) => CommandFailedEvent(
  id: id,
  at: at,
  deviceId: device.id,
  integration: 'hue',
  reason: .timeout,
  detail: 'No response within 5s',
);

/// Serves one page of [events], and a live stream that stays quiet.
class FakeEventLogRepository implements EventLogRepository {
  FakeEventLogRepository(this.events);

  final List<LogEvent> events;

  @override
  Future<EventLogPage> deviceEvents(String deviceId, {int? before}) async =>
      EventLogPage(events: events);

  @override
  Stream<LogEvent> watchDeviceEvents(String deviceId, {required int after}) =>
      StreamController<LogEvent>().stream;
}

void main() {
  Future<void> pumpTab(WidgetTester tester, List<LogEvent> events) =>
      withClock(Clock.fixed(now), () async {
        await tester.pumpWidget(
          RepositoryProvider<EventLogRepository>.value(
            value: FakeEventLogRepository(events),
            child: MaterialApp(
              theme: hearthTheme(.light),
              home: const Scaffold(
                body: SingleChildScrollView(child: EventsTab(device: device)),
              ),
            ),
          ),
        );
        await tester.pump();
      });

  group('EventsTab', () {
    testWidgets('groups the events per day, newest first', (tester) async {
      await pumpTab(tester, [
        changed(3, DateTime(2026, 12, 18, 9), from: false, to: true),
        changed(2, DateTime(2026, 12, 17, 22), from: true, to: false),
        changed(1, DateTime(2026, 12, 2, 8), to: true),
      ]);

      final headers = ['Today', 'Yesterday', 'Wed, Dec 2'].map(find.text);
      expect(headers, everyElement(findsOneWidget));
      final tops = [for (final header in headers) tester.getTopLeft(header).dy];
      expect(tops, orderedEquals([...tops]..sort()));
    });

    testWidgets('shows a change from the old to the new value', (tester) async {
      await pumpTab(tester, [changed(1, DateTime(2026, 12, 18, 9), from: false, to: true)]);

      expect(find.text('on'), findsOneWidget);
      expect(find.text('false → true'), findsOneWidget);
    });

    testWidgets('shows only the new value of a property seen for the first time', (tester) async {
      await pumpTab(tester, [changed(1, DateTime(2026, 12, 18, 9), to: true)]);

      expect(find.text('true'), findsOneWidget);
    });

    testWidgets('shows a number with the unit of its property, to at most two decimals', (
      tester,
    ) async {
      await pumpTab(tester, [changedNumber('brightness', from: 40, to: 80.456)]);

      expect(find.text('40% → 80.46%'), findsOneWidget);
    });

    testWidgets('shows a bare number for a property the device no longer has', (tester) async {
      await pumpTab(tester, [changedNumber('removed', from: 40, to: 80.5)]);

      expect(find.text('40 → 80.5'), findsOneWidget);
    });

    testWidgets('lights a change to an on state and leaves a change to off unlit', (tester) async {
      await pumpTab(tester, [
        changed(2, DateTime(2026, 12, 18, 9), from: false, to: true),
        changed(1, DateTime(2026, 12, 18, 8), from: true, to: false),
      ]);

      final tiles = tester.widgetList<IconTile>(find.byType(IconTile));
      expect(tiles.map((tile) => tile.lit), [true, false]);
      expect(tiles.first.color, hearthTheme(.light).colorScheme.primary);
    });

    testWidgets('highlights a failure in the error colour', (tester) async {
      await pumpTab(tester, [commandFailed(1, DateTime(2026, 12, 18, 9))]);

      final tile = tester.widget<IconTile>(find.byType(IconTile));
      expect(find.text('Command timed out'), findsOneWidget);
      expect(find.text('No response within 5s'), findsOneWidget);
      expect(tile.lit, isTrue);
      expect(tile.color, hearthTheme(.light).colorScheme.error);
    });

    testWidgets('shows only the events of the selected filter', (tester) async {
      await pumpTab(tester, [
        commandFailed(2, DateTime(2026, 12, 18, 9)),
        changed(1, DateTime(2026, 12, 18, 8), to: true),
      ]);

      await tester.tap(find.text('Commands 1'));
      await tester.pump();

      expect(find.text('Command timed out'), findsOneWidget);
      expect(find.text('on'), findsNothing);

      await tester.tap(find.text('All 2'));
      await tester.pump();

      expect(find.text('Command timed out'), findsOneWidget);
      expect(find.text('on'), findsOneWidget);
    });

    testWidgets('hides the filters while the events are all of one kind', (tester) async {
      await pumpTab(tester, [
        changed(2, DateTime(2026, 12, 18, 9), from: false, to: true),
        changed(1, DateTime(2026, 12, 18, 8), to: false),
      ]);

      expect(find.byType(FilterBar<EventLogFilter>), findsNothing);
    });

    testWidgets('shows the filters when the events are of more than one kind', (tester) async {
      await pumpTab(tester, [
        commandFailed(2, DateTime(2026, 12, 18, 9)),
        changed(1, DateTime(2026, 12, 18, 8), to: true),
      ]);

      expect(find.byType(FilterBar<EventLogFilter>), findsOneWidget);
    });
  });
}
