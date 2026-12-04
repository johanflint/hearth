import 'package:hearth_app/domain/device.dart';

enum DeviceFilter {
  all(null, .group),
  lights({.light}, .group),
  sensors({.motionSensor, .contactSensor, .presenceSensor}, .type),
  remotes({.remote}, .group),
  switches({.smartSwitch}, .group),
  unknown({.unknown}, .group);

  const DeviceFilter(this.types, this.sectionBy);

  final Set<DeviceType>? types; // null means all
  final SectionBy sectionBy;

  bool matches(DeviceType type) => types?.contains(type) ?? true;
}

enum SectionBy { group, type }

Map<String, Device> visibleDevices(Map<String, Device> devices, DeviceFilter filter) => {
  for (final entry in devices.entries)
    if (filter.matches(entry.value.type)) entry.key: entry.value,
};

/// The number of devices per filter, including filters without devices.
Map<DeviceFilter, int> countsFor(Iterable<Device> devices) => {
  for (final filter in DeviceFilter.values)
    filter: devices.where((d) => filter.matches(d.type)).length,
};

/// The selected filter might no longer have devices, and then falls back to [DeviceFilter.all].
DeviceFilter effectiveFilter(DeviceFilter selected, Map<DeviceFilter, int> counts) =>
    (counts[selected] ?? 0) > 0 ? selected : .all;
