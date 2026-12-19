import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/domain/log_event.dart';
import 'package:hearth_app/domain/property_value.dart';
import 'package:hearth_app/features/devices/detail/event_log_filter.dart';
import 'package:hearth_app/features/devices/detail/event_log_filter_cubit.dart';

final at = DateTime(2026, 12, 18, 9);

LogEvent changed(int id) => PropertyChangedEvent(
  id: id,
  at: at,
  deviceId: 'light-1',
  propertyName: 'on',
  oldValue: null,
  newValue: const BooleanValue(true),
  initiatedBy: .external,
);

LogEvent commandFailed(int id) => CommandFailedEvent(
  id: id,
  at: at,
  deviceId: 'light-1',
  integration: 'hue',
  reason: .timeout,
  detail: 'No response within 5s',
);

LogEvent flowFailed(int id) => FlowFailedEvent(id: id, at: at, flowId: 'evening', detail: 'Boom');

void main() {
  group('EventLogFilter.matches', () {
    test('matches every kind of event for all and for its own filter only', () {
      final cases = {
        changed(1): [EventLogFilter.all, EventLogFilter.state],
        commandFailed(2): [EventLogFilter.all, EventLogFilter.commands],
        flowFailed(3): [EventLogFilter.all, EventLogFilter.flows],
      };

      for (final MapEntry(key: event, value: expected) in cases.entries) {
        final matching = [
          for (final filter in EventLogFilter.values)
            if (filter.matches(event)) filter,
        ];
        expect(matching, expected, reason: '${event.runtimeType}');
      }
    });
  });

  group('visibleEvents', () {
    final events = [changed(4), commandFailed(3), changed(2), flowFailed(1)];

    test('keeps everything for all', () {
      expect(visibleEvents(events, .all).map((event) => event.id), [4, 3, 2, 1]);
    });

    test('keeps the matching events in order', () {
      expect(visibleEvents(events, .state).map((event) => event.id), [4, 2]);
      expect(visibleEvents(events, .commands).map((event) => event.id), [3]);
    });

    test('is empty when nothing matches', () {
      expect(visibleEvents([changed(1)], .flows), isEmpty);
    });
  });

  group('countsFor', () {
    test('counts zero for every filter without events', () {
      expect(countsFor([]), {for (final filter in EventLogFilter.values) filter: 0});
    });

    test('counts the events per filter', () {
      expect(countsFor([changed(3), changed(2), commandFailed(1)]), {
        EventLogFilter.all: 3,
        EventLogFilter.state: 2,
        EventLogFilter.commands: 1,
        EventLogFilter.flows: 0,
      });
    });
  });

  group('availableFilters', () {
    test('has only all without events', () {
      expect(availableFilters(countsFor([])), <EventLogFilter>[.all]);
    });

    test('has all and every filter with events, in filter order', () {
      final counts = countsFor([flowFailed(2), changed(1)]);

      expect(availableFilters(counts), <EventLogFilter>[.all, .state, .flows]);
    });

    test('skips filters missing from the counts', () {
      expect(availableFilters({EventLogFilter.commands: 1}), <EventLogFilter>[.all, .commands]);
    });
  });

  group('effectiveFilter', () {
    final counts = countsFor([changed(2), commandFailed(1)]);

    test('keeps a filter with events', () {
      expect(effectiveFilter(.commands, counts), EventLogFilter.commands);
    });

    test('keeps all', () {
      expect(effectiveFilter(.all, counts), EventLogFilter.all);
    });

    test('falls back to all for a filter without events', () {
      expect(effectiveFilter(.flows, counts), EventLogFilter.all);
    });

    test('falls back to all when there are no events', () {
      expect(effectiveFilter(.state, countsFor([])), EventLogFilter.all);
    });
  });

  group('EventLogFilterCubit', () {
    test('starts with all by default', () {
      expect(const EventLogFilterState().type, EventLogFilter.all);
    });

    test('selects a filter', () async {
      final cubit = EventLogFilterCubit(const EventLogFilterState());
      addTearDown(cubit.close);

      final types = cubit.stream.map((state) => state.type).take(2).toList();
      cubit
        ..select(.commands)
        ..select(.all);

      expect(await types, [EventLogFilter.commands, EventLogFilter.all]);
    });
  });
}
