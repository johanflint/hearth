import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/property.dart';
import 'package:hearth_app/domain/property_key.dart';
import 'package:hearth_app/features/devices/device_row_model.dart';

// Points on and off the black body curve
const warmWhiteXy = (x: 0.4599, y: 0.4106); // 2700 K
const redXy = (x: 0.675, y: 0.322);
const neutralXy = (x: 0.3127, y: 0.3290); // D65, renders as white

Device lightWith({
  bool? on,
  String? connectivity,
  double? brightness,
  double? kelvin,
  ({double x, double y})? xy,
}) => Device(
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
    if (brightness != null)
      'brightness': NumberProperty(
        name: 'brightness',
        type: .brightness,
        readonly: false,
        unit: .percentage,
        value: brightness,
      ),
    if (kelvin != null)
      'colorTemperature': NumberProperty(
        name: 'colorTemperature',
        type: .colorTemperature,
        readonly: false,
        unit: .kelvin,
        value: kelvin,
      ),
    if (xy != null)
      'color': ColorProperty(name: 'color', type: .color, readonly: false, x: xy.x, y: xy.y),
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

  group('summarize the details of a light', () {
    DeviceRowModel summarizeOn({double? brightness, double? kelvin, ({double x, double y})? xy}) =>
        summarize(
          lightWith(
            on: true,
            connectivity: 'connected',
            brightness: brightness,
            kelvin: kelvin,
            xy: xy,
          ),
        );

    test('shows the brightness and colour temperature of white light', () {
      final model = summarizeOn(brightness: 72, kelvin: 2700, xy: warmWhiteXy);

      expect(model.status, '72% · warm white');
      expect(model.tint, isNull);
    });

    test('names the colour, not the colour temperature, of a lamp showing a colour', () {
      final model = summarizeOn(brightness: 40, kelvin: 2700, xy: redXy);

      expect(model.status, '40% · red');
      expect(model.tint, isNotNull);
    });

    test('shows a colour when the lamp has no colour temperature', () {
      final model = summarizeOn(xy: redXy);

      expect(model.status, 'red');
      expect(model.tint, isNotNull);
    });

    test('does not name a pale colour after a colour temperature that is out of date', () {
      final model = summarizeOn(brightness: 50, kelvin: 2200, xy: neutralXy);

      expect(model.status, '50%');
      expect(model.tint, isNotNull);
    });

    test('shows only the brightness of a dimmable lamp', () {
      expect(summarizeOn(brightness: 72.4).status, '72%');
    });

    test('never shows 0% for a lamp that is on', () {
      expect(summarizeOn(brightness: 0.4).status, '1%');
    });

    test('rounds the brightness to the nearest percent', () {
      expect(summarizeOn(brightness: 99.6).status, '100%');
    });

    test('leaves out a brightness without a value', () {
      final device = lightWith(on: true, connectivity: 'connected', kelvin: 2700).withProperty(
        const NumberProperty(
          name: 'brightness',
          type: .brightness,
          readonly: false,
          unit: .percentage,
          value: null,
        ),
      );

      expect(summarize(device).status, 'warm white');
    });

    test('shows on for a pale colour without other details', () {
      final model = summarizeOn(xy: neutralXy);

      expect(model.status, 'On');
      expect(model.tint, isNotNull);
    });

    test('shows only the colour temperature without brightness', () {
      expect(summarizeOn(kelvin: 6500).status, 'daylight');
    });

    test('hides the details when off', () {
      final model = summarize(
        lightWith(on: false, connectivity: 'connected', brightness: 72, kelvin: 2700),
      );

      expect(model.status, 'Off');
    });

    test('hides the details when unreachable', () {
      final model = summarize(lightWith(on: true, connectivity: 'disconnected', brightness: 72));

      expect(model.status, 'Unreachable');
    });
  });
}
