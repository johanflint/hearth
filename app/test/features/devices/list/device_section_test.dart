import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/group.dart';
import 'package:hearth_app/features/devices/list/device_section.dart';

Device deviceWith(String id, [DeviceType type = .light]) => Device(
  id: id,
  integrationId: 'hue',
  type: type,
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

Map<String, Device> devicesOfTypes(Map<String, DeviceType> types) => {
  for (final MapEntry(key: id, value: type) in types.entries) id: deviceWith(id, type),
};

/// Each section as `title: device ids`, which reads well in a failing expectation.
List<String> summary(List<DeviceSection> sections) => [
  for (final section in sections)
    '${section.title}: ${section.devices.map((device) => device.id).join(', ')}',
];

void main() {
  group('sectionsFor by group', () {
    test('is empty without devices', () {
      expect(sectionsFor({}, [], .all), isEmpty);
      expect(
        sectionsFor({}, [
          groupWith('Kitchen', {'a'}),
        ], .all),
        isEmpty,
      );
    });

    test('puts all devices in one Devices section without groups', () {
      expect(summary(sectionsFor(devicesOf(['a', 'b']), [], .all)), ['Devices: a, b']);
    });

    test('makes a section per group, in the order of the groups', () {
      final groups = [
        groupWith('Kitchen', {'b'}),
        groupWith('Bedroom', {'a', 'c'}),
      ];

      expect(summary(sectionsFor(devicesOf(['a', 'b', 'c']), groups, .all)), [
        'Kitchen: b',
        'Bedroom: a, c',
      ]);
    });

    test('puts the ungrouped devices last, under Other', () {
      final groups = [
        groupWith('Kitchen', {'b'}),
      ];

      expect(summary(sectionsFor(devicesOf(['a', 'b', 'c']), groups, .all)), [
        'Kitchen: b',
        'Other: a, c',
      ]);
    });

    test('leaves out Other when every device is grouped', () {
      final groups = [
        groupWith('Kitchen', {'a', 'b'}),
      ];

      expect(summary(sectionsFor(devicesOf(['a', 'b']), groups, .all)), ['Kitchen: a, b']);
    });

    test('leaves out a group without devices', () {
      final groups = [
        groupWith('Kitchen', {}),
        groupWith('Bedroom', {'a'}),
      ];

      expect(summary(sectionsFor(devicesOf(['a']), groups, .all)), ['Bedroom: a']);
    });

    test('skips the ids of devices that are not in the snapshot', () {
      final groups = [
        groupWith('Kitchen', {'gone', 'a'}),
        groupWith('Attic', {'gone'}),
      ];

      expect(summary(sectionsFor(devicesOf(['a']), groups, .all)), ['Kitchen: a']);
    });

    test('keeps the snapshot order within a section, whatever the order of the group', () {
      final groups = [
        groupWith('Kitchen', {'c', 'a'}),
      ];

      expect(summary(sectionsFor(devicesOf(['a', 'b', 'c']), groups, .all)), [
        'Kitchen: a, c',
        'Other: b',
      ]);
    });

    test('shows a device in every group it is in', () {
      final groups = [
        groupWith('Kitchen', {'a'}),
        groupWith('Downstairs', {'a', 'b'}),
      ];

      expect(summary(sectionsFor(devicesOf(['a', 'b']), groups, .all)), [
        'Kitchen: a',
        'Downstairs: a, b',
      ]);
    });

    test('leaves out the devices outside the filter', () {
      final devices = devicesOfTypes({'a': .light, 'b': .motionSensor, 'c': .light});
      final groups = [
        groupWith('Kitchen', {'a', 'b'}),
      ];

      expect(summary(sectionsFor(devices, groups, .lights)), ['Kitchen: a', 'Other: c']);
    });

    test('leaves out a group with only devices outside the filter', () {
      final devices = devicesOfTypes({'a': .light, 'b': .remote});
      final groups = [
        groupWith('Kitchen', {'b'}),
        groupWith('Bedroom', {'a'}),
      ];

      expect(summary(sectionsFor(devices, groups, .lights)), ['Bedroom: a']);
    });
  });

  group('sectionsFor by type', () {
    test('is empty without matching devices', () {
      expect(sectionsFor(devicesOfTypes({'a': .light}), [], .sensors), isEmpty);
    });

    test('makes a section per type, in the order of the device types', () {
      final devices = devicesOfTypes({
        'a': .presenceSensor,
        'b': .contactSensor,
        'c': .motionSensor,
      });

      expect(summary(sectionsFor(devices, [], .sensors)), [
        'Motion sensors: c',
        'Contact sensors: b',
        'Presence sensors: a',
      ]);
    });

    test('leaves out the types without devices', () {
      final devices = devicesOfTypes({'a': .motionSensor, 'b': .presenceSensor});

      expect(summary(sectionsFor(devices, [], .sensors)), [
        'Motion sensors: a',
        'Presence sensors: b',
      ]);
    });

    test('leaves out the devices outside the filter', () {
      final devices = devicesOfTypes({'a': .light, 'b': .motionSensor, 'c': .remote});

      expect(summary(sectionsFor(devices, [], .sensors)), ['Motion sensors: b']);
    });

    test('keeps the snapshot order within a section', () {
      final devices = devicesOfTypes({'c': .motionSensor, 'a': .contactSensor, 'b': .motionSensor});

      expect(summary(sectionsFor(devices, [], .sensors)), [
        'Motion sensors: c, b',
        'Contact sensors: a',
      ]);
    });

    test('ignores the groups, so a device appears once', () {
      final devices = devicesOfTypes({'a': .motionSensor, 'b': .contactSensor});
      final groups = [
        groupWith('Kitchen', {'a'}),
        groupWith('Downstairs', {'a', 'b'}),
      ];

      expect(summary(sectionsFor(devices, groups, .sensors)), [
        'Motion sensors: a',
        'Contact sensors: b',
      ]);
    });
  });

  group('sectionsFor with a search', () {
    test('leaves out the devices that do not match', () {
      final groups = [
        groupWith('Kitchen', {'a', 'b'}),
      ];

      expect(summary(sectionsFor(devicesOf(['a', 'b', 'c']), groups, .all, search: 'light b')), [
        'Kitchen: b',
      ]);
    });

    test('drops the sections without matches when sectioned by type', () {
      final devices = devicesOfTypes({'a': .motionSensor, 'b': .contactSensor});

      expect(summary(sectionsFor(devices, [], .sensors, search: 'light a')), ['Motion sensors: a']);
    });

    test('is empty when nothing matches', () {
      expect(sectionsFor(devicesOf(['a']), [], .all, search: 'kitchen'), isEmpty);
    });
  });
}
