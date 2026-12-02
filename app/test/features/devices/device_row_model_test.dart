import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/property.dart';
import 'package:hearth_app/domain/property_key.dart';
import 'package:hearth_app/features/devices/device_row_model.dart';

Device lightWith({bool? on, String? connectivity}) => Device(
  id: 'light-1',
  type: .light,
  manufacturer: 'Signify',
  modelId: 'LCA001',
  productName: 'Hue color lamp',
  name: 'OmniGlow',
  claimable: false,
  properties: {
    if (on != null) 'on': BooleanProperty(name: 'on', type: .on, readonly: false, value: on),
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

void main() {
  group('summarize a light', () {
    test('takes the name and connectivity from the device', () {
      final model = summarize(lightWith(on: true, connectivity: 'issues'));

      expect(model.name, 'OmniGlow');
      expect(model.connectivity, Connectivity.issues);
    });

    test('is on and lit when connected and on', () {
      final model = summarize(lightWith(on: true, connectivity: 'connected'));

      expect(model.status, 'On');
      expect(model.lit, isTrue);
    });

    test('is off and unlit when connected and off', () {
      final model = summarize(lightWith(on: false, connectivity: 'connected'));

      expect(model.status, 'Off');
      expect(model.lit, isFalse);
    });

    test('is off and unlit when the device does not report on', () {
      final model = summarize(lightWith(connectivity: 'connected'));

      expect(model.status, 'Off');
      expect(model.lit, isFalse);
    });

    test('is unreachable and unlit when disconnected, even if last known on', () {
      final model = summarize(lightWith(on: true, connectivity: 'disconnected'));

      expect(model.status, 'Unreachable');
      expect(model.lit, isFalse);
    });

    test('reports connection issues but stays lit when on', () {
      final model = summarize(lightWith(on: true, connectivity: 'issues'));

      expect(model.status, 'Connection issues');
      expect(model.lit, isTrue);
    });

    test('reports connection issues and is unlit when off', () {
      final model = summarize(lightWith(on: false, connectivity: 'issues'));

      expect(model.status, 'Connection issues');
      expect(model.lit, isFalse);
    });

    test('shows the on state when connectivity is unknown', () {
      final model = summarize(lightWith(on: true));

      expect(model.connectivity, Connectivity.unknown);
      expect(model.status, 'On');
      expect(model.lit, isTrue);
    });
  });
}
