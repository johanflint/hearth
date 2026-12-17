import 'package:collection/collection.dart';
import 'package:flutter/foundation.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/group.dart';
import 'package:hearth_app/features/devices/list/device_filter.dart';
import 'package:hearth_app/features/devices/list/device_type_extension.dart';

@immutable
class DeviceSection {
  const DeviceSection(this.title, this.devices);

  final String title;
  final List<Device> devices;
}

/// The sections to show for the devices matching [filter], split as the filter describes.
List<DeviceSection> sectionsFor(
  Map<String, Device> devices,
  List<Group> groups,
  DeviceFilter filter, {
  String search = '',
  bool unreachableOnly = false,
}) {
  final visible = visibleDevices(devices, filter, search: search, unreachableOnly: unreachableOnly);
  return switch (filter.sectionBy) {
    .group => _sectionsByGroup(visible, groups),
    .type => _sectionsByType(visible.values),
  };
}

/// Returns one section per group with devices, in the order given, then the ungrouped devices.
/// Devices keep the snapshot order; a device in several groups appears in each.
List<DeviceSection> _sectionsByGroup(Map<String, Device> devices, List<Group> groups) {
  final sections = <DeviceSection>[];
  final groupedDevices = <String>{};

  for (final group in groups) {
    final members = [
      for (final device in devices.values)
        if (group.deviceIds.contains(device.id)) device,
    ];
    if (members.isNotEmpty) {
      sections.add(DeviceSection(group.name, members));
      groupedDevices.addAll(group.deviceIds);
    }
  }

  final otherDevices = [
    for (final device in devices.values)
      if (!groupedDevices.contains(device.id)) device,
  ];
  if (otherDevices.isNotEmpty) {
    sections.add(DeviceSection(groups.isEmpty ? 'Devices' : 'Other', otherDevices));
  }
  return sections;
}

/// One section per type with devices, in [DeviceType] order. Devices keep the snapshot order.
List<DeviceSection> _sectionsByType(Iterable<Device> devices) {
  final byType = devices.groupListsBy((device) => device.type);
  return [
    for (final type in DeviceType.values)
      if (byType[type] case final members?) DeviceSection(type.toSectionLabel, members),
  ];
}
