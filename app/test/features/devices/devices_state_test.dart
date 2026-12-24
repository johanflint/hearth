import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/property.dart';
import 'package:hearth_app/features/devices/devices_bloc.dart';

Device deviceWith(String id, {String? connectivity}) => Device(
  id: id,
  integrationId: 'hue',
  type: .light,
  manufacturer: 'Signify',
  modelId: 'LCA001',
  productName: 'Hue color lamp',
  name: 'Light $id',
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

DevicesState stateOf(List<Device> devices) =>
    DevicesState(devices: {for (final device in devices) device.id: device});

void main() {
  group('DevicesState.disconnectedCount', () {
    test('is zero without devices', () {
      expect(const DevicesState().disconnectedCount, 0);
    });

    test('counts only disconnected devices', () {
      final state = stateOf([
        deviceWith('a', connectivity: 'connected'),
        deviceWith('b', connectivity: 'issues'),
        deviceWith('c', connectivity: 'disconnected'),
        deviceWith('d', connectivity: 'unknown'),
        deviceWith('e', connectivity: 'disconnected'),
      ]);

      expect(state.disconnectedCount, 2);
    });

    test('does not count devices that do not report connectivity', () {
      expect(stateOf([deviceWith('a')]).disconnectedCount, 0);
    });
  });
}
