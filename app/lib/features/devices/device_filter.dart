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

Map<String, Device> visibleDevices(
  Map<String, Device> devices,
  DeviceFilter filter, {
  String search = '',
}) {
  final query = search.trim().toLowerCase();
  return {
    for (final entry in devices.entries)
      if (filter.matches(entry.value.type) && entry.value.name.toLowerCase().contains(query))
        entry.key: entry.value,
  };
}

/// The number of devices per filter, including filters without devices.
Map<DeviceFilter, int> countsFor(Iterable<Device> devices) => {
  for (final filter in DeviceFilter.values)
    filter: devices.where((d) => filter.matches(d.type)).length,
};

/// The number of devices per filter whose name matches [search].
Map<DeviceFilter, int> matchCountsFor(Map<String, Device> devices, String search) =>
    countsFor(visibleDevices(devices, .all, search: search).values);

/// [DeviceFilter.all], plus every filter that has devices.
List<DeviceFilter> availableFilters(Map<DeviceFilter, int> counts) => [
  for (final filter in DeviceFilter.values)
    if (filter == .all || (counts[filter] ?? 0) > 0) filter,
];

/// [selected], or [DeviceFilter.all] when [counts] has no devices for it, such as when its devices
/// are gone or none match the search.
DeviceFilter effectiveFilter(DeviceFilter selected, Map<DeviceFilter, int> counts) =>
    (counts[selected] ?? 0) > 0 ? selected : .all;
