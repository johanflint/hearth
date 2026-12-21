import 'package:hearth_app/domain/log_event.dart';

enum EventLogFilter {
  all,
  state,
  commands,
  flows;

  bool matches(LogEvent event) =>
      this == .all ||
      switch (event) {
        PropertyChangedEvent() => this == .state,
        CommandFailedEvent() => this == .commands,
        FlowFailedEvent() => this == .flows,
      };
}

List<LogEvent> visibleEvents(List<LogEvent> events, EventLogFilter filter) =>
    events.where(filter.matches).toList();

/// The number of events per filter, including filters without events.
Map<EventLogFilter, int> countsFor(Iterable<LogEvent> events) => {
  for (final filter in EventLogFilter.values) filter: events.where(filter.matches).length,
};

/// [EventLogFilter.all], plus every filter that has events.
List<EventLogFilter> availableFilters(Map<EventLogFilter, int> counts) => [
  for (final filter in EventLogFilter.values)
    if (filter == .all || (counts[filter] ?? 0) > 0) filter,
];

/// [selected], or [EventLogFilter.all] when [counts] has no events for it.
EventLogFilter effectiveFilter(EventLogFilter selected, Map<EventLogFilter, int> counts) =>
    (counts[selected] ?? 0) > 0 ? selected : .all;
