import 'package:hearth_app/features/devices/list/device_filter.dart';

extension DeviceFilterLabel on DeviceFilter {
  String toLabel() => switch (this) {
    .all => 'All',
    .lights => 'Lights',
    .sensors => 'Sensors',
    .remotes => 'Remotes',
    .switches => 'Switches',
    .unknown => 'Unknown',
  };
}
