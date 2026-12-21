import 'package:hearth_app/features/devices/detail/event_log_filter.dart';

extension EventLogFilterLabel on EventLogFilter {
  String toLabel() => switch (this) {
    .all => 'All',
    .state => 'State',
    .commands => 'Commands',
    .flows => 'Flows',
  };
}
