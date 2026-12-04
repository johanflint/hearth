import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/group.dart';
import 'package:hearth_app/features/devices/device_section.dart';

Device deviceWith(String id) => Device(
  id: id,
  type: .light,
  manufacturer: 'Signify',
  modelId: 'LCA001',
  productName: 'Hue color lamp',
  name: 'Light $id',
  claimable: false,
  properties: const {},
);

Group groupWith(String name, Set<String> deviceIds) =>
    Group(id: 'group-$name', name: name, deviceIds: deviceIds, revision: 1, owner: .hearth);

Map<String, Device> devicesOf(List<String> ids) => {for (final id in ids) id: deviceWith(id)};

/// Each section as `title: device ids`, which reads well in a failing expectation.
List<String> summary(List<DeviceSection> sections) => [
  for (final section in sections)
    '${section.title}: ${section.devices.map((device) => device.id).join(', ')}',
];

void main() {
  group('sectionsFor', () {
    test('is empty without devices', () {
      expect(sectionsFor({}, []), isEmpty);
      expect(
        sectionsFor({}, [
          groupWith('Kitchen', {'a'}),
        ]),
        isEmpty,
      );
    });

    test('puts all devices in one Devices section without groups', () {
      expect(summary(sectionsFor(devicesOf(['a', 'b']), [])), ['Devices: a, b']);
    });

    test('makes a section per group, in the order of the groups', () {
      final groups = [
        groupWith('Kitchen', {'b'}),
        groupWith('Bedroom', {'a', 'c'}),
      ];

      expect(summary(sectionsFor(devicesOf(['a', 'b', 'c']), groups)), [
        'Kitchen: b',
        'Bedroom: a, c',
      ]);
    });

    test('puts the ungrouped devices last, under Other', () {
      final groups = [
        groupWith('Kitchen', {'b'}),
      ];

      expect(summary(sectionsFor(devicesOf(['a', 'b', 'c']), groups)), [
        'Kitchen: b',
        'Other: a, c',
      ]);
    });

    test('leaves out Other when every device is grouped', () {
      final groups = [
        groupWith('Kitchen', {'a', 'b'}),
      ];

      expect(summary(sectionsFor(devicesOf(['a', 'b']), groups)), ['Kitchen: a, b']);
    });

    test('leaves out a group without devices', () {
      final groups = [
        groupWith('Kitchen', {}),
        groupWith('Bedroom', {'a'}),
      ];

      expect(summary(sectionsFor(devicesOf(['a']), groups)), ['Bedroom: a']);
    });

    test('skips the ids of devices that are not in the snapshot', () {
      final groups = [
        groupWith('Kitchen', {'gone', 'a'}),
        groupWith('Attic', {'gone'}),
      ];

      expect(summary(sectionsFor(devicesOf(['a']), groups)), ['Kitchen: a']);
    });

    test('keeps the snapshot order within a section, whatever the order of the group', () {
      final groups = [
        groupWith('Kitchen', {'c', 'a'}),
      ];

      expect(summary(sectionsFor(devicesOf(['a', 'b', 'c']), groups)), [
        'Kitchen: a, c',
        'Other: b',
      ]);
    });

    test('shows a device in every group it is in', () {
      final groups = [
        groupWith('Kitchen', {'a'}),
        groupWith('Downstairs', {'a', 'b'}),
      ];

      expect(summary(sectionsFor(devicesOf(['a', 'b']), groups)), [
        'Kitchen: a',
        'Downstairs: a, b',
      ]);
    });
  });
}
