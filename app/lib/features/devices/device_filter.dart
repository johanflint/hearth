import 'package:hearth_app/domain/device.dart';

enum DeviceFilter {
  all(null),
  lights({.light}),
  sensors({.motionSensor, .contactSensor, .presenceSensor}),
  remotes({.remote}),
  switches({.smartSwitch}),
  unknown({.unknown});

  const DeviceFilter(this.types);

  final Set<DeviceType>? types; // null means all

  bool matches(DeviceType type) => types?.contains(type) ?? true;
}

Map<String, Device> visibleDevices(Map<String, Device> devices, DeviceFilter filter) => {
  for (final entry in devices.entries)
    if (filter.matches(entry.value.type)) entry.key: entry.value,
};

/// The number of devices per filter, including filters without devices.
Map<DeviceFilter, int> countsFor(Iterable<Device> devices) => {
  for (final filter in DeviceFilter.values)
    filter: devices.where((d) => filter.matches(d.type)).length,
};

/// A stored filter might no longer have associated devices and falls back to [DeviceFilter.all].
DeviceFilter effectiveFilter(DeviceFilter selected, Map<DeviceFilter, int> counts) =>
    (counts[selected] ?? 0) > 0 ? selected : .all;
