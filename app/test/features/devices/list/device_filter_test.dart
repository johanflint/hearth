import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/property.dart';
import 'package:hearth_app/features/devices/list/device_filter.dart';
import 'package:hearth_app/features/devices/list/device_filter_cubit.dart';

Device deviceOf(String id, DeviceType type, {String? name, String? connectivity}) => Device(
  id: id,
  integrationId: 'hue',
  type: type,
  manufacturer: 'Signify',
  modelId: 'LCA001',
  productName: 'Hue color lamp',
  name: name ?? 'Device $id',
  claimable: false,
  properties: {
    if (connectivity != null)
      'connectivity': EnumValueProperty(
        name: 'connectivity',
        type: .connectivity,
        readonly: true,
        value: connectivity,
        allowedValues: const ['connected', 'issues', 'disconnected', 'unknown'],
      ),
  },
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

  group('visibleDevices with a search', () {
    final devices = {
      'a': deviceOf('a', .light, name: 'Desk lamp'),
      'b': deviceOf('b', .motionSensor, name: 'Hall sensor'),
      'c': deviceOf('c', .light, name: 'Hall ceiling'),
    };

    test('keeps the devices whose name contains the search, in order', () {
      expect(visibleDevices(devices, .all, search: 'hall').keys, ['b', 'c']);
    });

    test('ignores case', () {
      expect(visibleDevices(devices, .all, search: 'DESK').keys, ['a']);
    });

    test('ignores surrounding whitespace', () {
      expect(visibleDevices(devices, .all, search: '  desk ').keys, ['a']);
      expect(visibleDevices(devices, .all, search: '   ').keys, ['a', 'b', 'c']);
    });

    test('keeps only devices that match both the filter and the search', () {
      expect(visibleDevices(devices, .lights, search: 'hall').keys, ['c']);
    });

    test('is empty when no name matches', () {
      expect(visibleDevices(devices, .all, search: 'kitchen'), isEmpty);
    });

    test('is empty when the search matches only other types', () {
      expect(visibleDevices(devices, .lights, search: 'sensor'), isEmpty);
    });
  });

  group('visibleDevices when unreachable only', () {
    final devices = {
      'a': deviceOf('a', .light, name: 'Hall lamp', connectivity: 'disconnected'),
      'b': deviceOf('b', .motionSensor, name: 'Hall sensor', connectivity: 'disconnected'),
      'c': deviceOf('c', .light, name: 'Desk lamp', connectivity: 'connected'),
      'd': deviceOf('d', .light, name: 'Hue lamp', connectivity: 'issues'),
      'e': deviceOf('e', .light, name: 'Old lamp'),
    };

    test('keeps only the disconnected devices', () {
      expect(visibleDevices(devices, .all, unreachableOnly: true).keys, ['a', 'b']);
    });

    test('keeps everything when off', () {
      expect(visibleDevices(devices, .all).keys, ['a', 'b', 'c', 'd', 'e']);
    });

    test('combines with the filter and the search', () {
      expect(visibleDevices(devices, .lights, unreachableOnly: true).keys, ['a']);
      expect(visibleDevices(devices, .all, search: 'sensor', unreachableOnly: true).keys, ['b']);
      expect(visibleDevices(devices, .all, search: 'desk', unreachableOnly: true), isEmpty);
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

  group('matchCountsFor', () {
    test('counts only the devices whose name matches, per filter', () {
      final devices = {
        'a': deviceOf('a', .light, name: 'Hall lamp'),
        'b': deviceOf('b', .motionSensor, name: 'Hall sensor'),
        'c': deviceOf('c', .light, name: 'Desk lamp'),
      };

      expect(matchCountsFor(devices, 'hall'), {
        DeviceFilter.all: 2,
        DeviceFilter.lights: 1,
        DeviceFilter.sensors: 1,
        DeviceFilter.remotes: 0,
        DeviceFilter.switches: 0,
        DeviceFilter.unknown: 0,
      });
    });
  });

  group('matchCountsFor when unreachable only', () {
    test('counts only the disconnected devices, per filter', () {
      final devices = {
        'a': deviceOf('a', .light, connectivity: 'disconnected'),
        'b': deviceOf('b', .light, connectivity: 'connected'),
        'c': deviceOf('c', .motionSensor, connectivity: 'disconnected'),
      };

      final counts = matchCountsFor(devices, '', unreachableOnly: true);

      expect(counts[DeviceFilter.all], 2);
      expect(counts[DeviceFilter.lights], 1);
      expect(counts[DeviceFilter.sensors], 1);
      expect(counts[DeviceFilter.remotes], 0);
    });
  });

  group('availableFilters', () {
    test('has only all without devices', () {
      expect(availableFilters(countsFor([])), <DeviceFilter>[.all]);
    });

    test('has all and every filter with devices, in filter order', () {
      final counts = countsFor(devicesOf({'a': .remote, 'b': .light}).values);

      expect(availableFilters(counts), <DeviceFilter>[.all, .lights, .remotes]);
    });

    test('skips filters missing from the counts', () {
      expect(availableFilters({DeviceFilter.lights: 1}), <DeviceFilter>[.all, .lights]);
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
    /// Each state as `type "search"`, which reads well in a failing expectation.
    String summary(DeviceFilterState state) => '${state.type.name} "${state.search}"';

    test('starts with the given state', () {
      final cubit = DeviceFilterCubit(const DeviceFilterState(type: .lights, search: 'desk'));
      addTearDown(cubit.close);

      expect(summary(cubit.state), 'lights "desk"');
    });

    test('starts with all and no search by default', () {
      expect(summary(const DeviceFilterState()), 'all ""');
    });

    test('keeps the search when selecting a filter', () async {
      final cubit = DeviceFilterCubit(const DeviceFilterState(search: 'desk'));
      addTearDown(cubit.close);

      final states = cubit.stream.map(summary).take(2).toList();
      cubit
        ..select(.lights)
        ..select(.all);

      expect(await states, ['lights "desk"', 'all "desk"']);
    });

    test('keeps the filter when searching', () async {
      final cubit = DeviceFilterCubit(const DeviceFilterState(type: .lights));
      addTearDown(cubit.close);

      final states = cubit.stream.map(summary).take(2).toList();
      cubit
        ..search('de')
        ..search('');

      expect(await states, ['lights "de"', 'lights ""']);
    });

    test('toggles the unreachable filter, keeping the filter and the search', () async {
      final cubit = DeviceFilterCubit(const DeviceFilterState(type: .lights, search: 'desk'));
      addTearDown(cubit.close);

      final states = cubit.stream.take(2).toList();
      cubit
        ..toggleUnreachable()
        ..toggleUnreachable();

      final emitted = await states;
      expect(emitted.map((state) => state.unreachableOnly), [true, false]);
      expect(emitted.map(summary), ['lights "desk"', 'lights "desk"']);
    });

    test('keeps the unreachable filter when selecting a filter or searching', () {
      final cubit = DeviceFilterCubit(const DeviceFilterState(unreachableOnly: true));
      addTearDown(cubit.close);

      cubit
        ..select(.lights)
        ..search('de');

      expect(cubit.state.unreachableOnly, isTrue);
    });

    test('clears the unreachable filter', () {
      final cubit = DeviceFilterCubit(const DeviceFilterState(unreachableOnly: true));
      addTearDown(cubit.close);

      cubit.clearUnreachable();

      expect(cubit.state.unreachableOnly, isFalse);
    });

    test('does not emit when clearing an unreachable filter that is off', () async {
      final cubit = DeviceFilterCubit(const DeviceFilterState());
      addTearDown(cubit.close);

      final states = cubit.stream.toList();
      cubit.clearUnreachable();
      await cubit.close();

      expect(await states, isEmpty);
    });
  });
}
