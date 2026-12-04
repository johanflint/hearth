import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/features/devices/device_filter.dart';
import 'package:hearth_app/features/devices/device_filter_cubit.dart';

Device deviceOf(String id, DeviceType type) => Device(
  id: id,
  type: type,
  manufacturer: 'Signify',
  modelId: 'LCA001',
  productName: 'Hue color lamp',
  name: 'Device $id',
  claimable: false,
  properties: const {},
);

Map<String, Device> devicesOf(Map<String, DeviceType> types) => {
  for (final MapEntry(key: id, value: type) in types.entries) id: deviceOf(id, type),
};

void main() {
  group('DeviceFilter.matches', () {
    test('matches every type for all', () {
      for (final type in DeviceType.values) {
        expect(DeviceFilter.all.matches(type), isTrue, reason: '$type');
      }
    });

    test('matches every type to exactly one other filter', () {
      for (final type in DeviceType.values) {
        final matching = [
          for (final filter in DeviceFilter.values)
            if (filter != .all && filter.matches(type)) filter,
        ];
        expect(matching, hasLength(1), reason: '$type matches $matching');
      }
    });

    test('groups the sensor types', () {
      expect(DeviceFilter.sensors.matches(.motionSensor), isTrue);
      expect(DeviceFilter.sensors.matches(.contactSensor), isTrue);
      expect(DeviceFilter.sensors.matches(.presenceSensor), isTrue);
      expect(DeviceFilter.sensors.matches(.light), isFalse);
    });

    test('keeps remotes and switches apart', () {
      expect(DeviceFilter.remotes.matches(.remote), isTrue);
      expect(DeviceFilter.remotes.matches(.smartSwitch), isFalse);
      expect(DeviceFilter.switches.matches(.smartSwitch), isTrue);
      expect(DeviceFilter.switches.matches(.remote), isFalse);
    });

    test('matches unknown devices to unknown only', () {
      expect(DeviceFilter.unknown.matches(.unknown), isTrue);
      expect(DeviceFilter.unknown.matches(.light), isFalse);
    });
  });

  group('visibleDevices', () {
    final devices = devicesOf({'a': .light, 'b': .motionSensor, 'c': .light, 'd': .unknown});

    test('keeps everything for all', () {
      expect(visibleDevices(devices, .all).keys, ['a', 'b', 'c', 'd']);
    });

    test('keeps the matching devices in order', () {
      expect(visibleDevices(devices, .lights).keys, ['a', 'c']);
      expect(visibleDevices(devices, .sensors).keys, ['b']);
      expect(visibleDevices(devices, .unknown).keys, ['d']);
    });

    test('is empty when nothing matches', () {
      expect(visibleDevices(devices, .remotes), isEmpty);
    });
  });

  group('countsFor', () {
    test('counts zero for every filter without devices', () {
      expect(countsFor([]), {for (final filter in DeviceFilter.values) filter: 0});
    });

    test('counts the devices per filter', () {
      final devices = devicesOf({
        'a': .light,
        'b': .light,
        'c': .motionSensor,
        'd': .presenceSensor,
        'e': .remote,
        'f': .unknown,
      });

      expect(countsFor(devices.values), {
        DeviceFilter.all: 6,
        DeviceFilter.lights: 2,
        DeviceFilter.sensors: 2,
        DeviceFilter.remotes: 1,
        DeviceFilter.switches: 0,
        DeviceFilter.unknown: 1,
      });
    });

    test('counts zero for a filter without devices', () {
      final counts = countsFor(devicesOf({'a': .light}).values);

      expect(counts[DeviceFilter.remotes], 0);
    });
  });

  group('effectiveFilter', () {
    final counts = countsFor(devicesOf({'a': .light, 'b': .light, 'c': .remote}).values);

    test('keeps a filter with devices', () {
      expect(effectiveFilter(.lights, counts), DeviceFilter.lights);
    });

    test('keeps all', () {
      expect(effectiveFilter(.all, counts), DeviceFilter.all);
    });

    test('falls back to all for a filter without devices', () {
      expect(effectiveFilter(.sensors, counts), DeviceFilter.all);
    });

    test('falls back to all for a filter missing from the counts', () {
      expect(effectiveFilter(.lights, {DeviceFilter.all: 3}), DeviceFilter.all);
    });

    test('falls back to all when there are no devices', () {
      expect(effectiveFilter(.lights, countsFor([])), DeviceFilter.all);
    });
  });

  group('DeviceFilterCubit', () {
    test('starts with the given filter', () {
      expect(DeviceFilterCubit(.all).state, DeviceFilter.all);
    });

    test('emits the selected filter', () {
      final cubit = DeviceFilterCubit(.all);
      addTearDown(cubit.close);

      expectLater(cubit.stream, emitsInOrder([DeviceFilter.lights, DeviceFilter.all]));
      cubit
        ..select(.lights)
        ..select(.all);
    });
  });
}
