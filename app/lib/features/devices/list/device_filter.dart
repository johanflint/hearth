import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/property_key.dart';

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

Map<String, Device> visibleDevices(
  Map<String, Device> devices,
  DeviceFilter filter, {
  String search = '',
  bool unreachableOnly = false,
}) {
  final query = search.trim().toLowerCase();
  return {
    for (final MapEntry(:key, value: device) in devices.entries)
      if (filter.matches(device.type) &&
          device.name.toLowerCase().contains(query) &&
          (!unreachableOnly || device.isUnreachable))
        key: device,
  };
}

/// The number of devices per filter, including filters without devices.
Map<DeviceFilter, int> countsFor(Iterable<Device> devices) => {
  for (final filter in DeviceFilter.values)
    filter: devices.where((d) => filter.matches(d.type)).length,
};

/// The number of devices per filter whose name matches [search].
Map<DeviceFilter, int> matchCountsFor(
  Map<String, Device> devices,
  String search, {
  bool unreachableOnly = false,
}) => countsFor(
  visibleDevices(devices, .all, search: search, unreachableOnly: unreachableOnly).values,
);

/// [DeviceFilter.all], plus every filter that has devices.
List<DeviceFilter> availableFilters(Map<DeviceFilter, int> counts) => [
  for (final filter in DeviceFilter.values)
    if (filter == .all || (counts[filter] ?? 0) > 0) filter,
];

/// [selected], or [DeviceFilter.all] when [counts] has no devices for it, such as when its devices
/// are gone or none match the search.
DeviceFilter effectiveFilter(DeviceFilter selected, Map<DeviceFilter, int> counts) =>
    (counts[selected] ?? 0) > 0 ? selected : .all;
