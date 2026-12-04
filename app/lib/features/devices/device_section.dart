import 'package:flutter/foundation.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/group.dart';

@immutable
class DeviceSection {
  const DeviceSection(this.title, this.devices);

  final String title;
  final List<Device> devices;
}

/// Returns one section per group with devices, in the order given, then the ungrouped devices.
/// Devices keep the snapshot order; a device in several groups appears in every each.
List<DeviceSection> sectionsFor(Map<String, Device> devices, List<Group> groups) {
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
