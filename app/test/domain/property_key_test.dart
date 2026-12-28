import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/property.dart';
import 'package:hearth_app/domain/property_key.dart';

Device deviceWith(Iterable<Property> properties) => Device(
  id: 'device-1',
  integrationId: 'hue',
  type: .light,
  manufacturer: 'Signify',
  modelId: 'LCA001',
  productName: 'Hue color lamp',
  name: 'OmniGlow',
  claimable: false,
  properties: {for (final property in properties) property.name: property},
);

BooleanProperty boolean(PropertyType type) =>
    BooleanProperty(name: type.name, type: type, readonly: false, value: true);

ColorProperty color(PropertyType type) =>
    ColorProperty(name: type.name, type: type, readonly: false, x: 0.3, y: 0.3);

DateTimeProperty dateTime(PropertyType type) =>
    DateTimeProperty(name: type.name, type: type, readonly: true, value: null);

EnumValueProperty enumValue(PropertyType type, {String? value}) => EnumValueProperty(
  name: type.name,
  type: type,
  readonly: true,
  value: value,
  allowedValues: const [],
);

NumberProperty number(PropertyType type) =>
    NumberProperty(name: type.name, type: type, readonly: true, unit: .none, value: 1);

void main() {
  group('PropertyKeys', () {
    final covered = <PropertyType>{};

    // `P` is inferred from both arguments, so the sample's class has to match the key's
    void finds<P extends Property>(PropertyKey<P> key, P Function(PropertyType) sample) {
      covered.add(key.type);
      test(key.type.name, () {
        final property = sample(key.type);

        expect(deviceWith([property]).property(key), same(property));
      });
    }

    finds(PropertyKeys.batteryLevel, number);
    finds(PropertyKeys.batteryState, enumValue);
    finds(PropertyKeys.brightness, number);
    finds(PropertyKeys.button, enumValue);
    finds(PropertyKeys.buttonLastChanged, dateTime);
    finds(PropertyKeys.color, color);
    finds(PropertyKeys.colorTemperature, number);
    finds(PropertyKeys.contactSensor, enumValue);
    finds(PropertyKeys.contactSensorLastChanged, dateTime);
    finds(PropertyKeys.connectivity, enumValue);
    finds(PropertyKeys.enabled, boolean);
    finds(PropertyKeys.illuminance, number);
    finds(PropertyKeys.illuminanceLastChanged, dateTime);
    finds(PropertyKeys.motion, boolean);
    finds(PropertyKeys.motionLastChanged, dateTime);
    finds(PropertyKeys.motionSensitivity, number);
    finds(PropertyKeys.on, boolean);
    finds(PropertyKeys.presence, boolean);
    finds(PropertyKeys.tampered, boolean);
    finds(PropertyKeys.tamperedLastChanged, dateTime);
    finds(PropertyKeys.temperature, number);
    finds(PropertyKeys.temperatureLastChanged, dateTime);

    test('has a key for every property type but unknown', () {
      final expected = PropertyType.values.toSet()..remove(PropertyType.unknown);

      expect(covered, expected);
    });
  });

  group('Device.property', () {
    test('finds the property among others', () {
      final brightness = number(.brightness);
      final device = deviceWith([boolean(.on), brightness, number(.temperature)]);

      expect(device.property(PropertyKeys.brightness), same(brightness));
    });

    test('returns null when the device lacks the property', () {
      expect(deviceWith([boolean(.on)]).property(PropertyKeys.brightness), isNull);
    });

    test('returns null when the server sends another kind than the key expects', () {
      final device = deviceWith([boolean(.brightness)]);

      expect(device.property(PropertyKeys.brightness), isNull);
    });
  });

  group('Device.connectivity', () {
    Connectivity connectivityOf(String? value) =>
        deviceWith([enumValue(.connectivity, value: value)]).connectivity;

    test('parses every known value', () {
      expect(connectivityOf('connected'), Connectivity.connected);
      expect(connectivityOf('issues'), Connectivity.issues);
      expect(connectivityOf('disconnected'), Connectivity.disconnected);
      expect(connectivityOf('unknown'), Connectivity.unknown);
    });

    test('is unknown for a value the app does not know', () {
      expect(connectivityOf('hibernating'), Connectivity.unknown);
    });

    test('is unknown without a value', () {
      expect(connectivityOf(null), Connectivity.unknown);
    });

    test('is unknown when the device has no connectivity property', () {
      expect(deviceWith([boolean(.on)]).connectivity, Connectivity.unknown);
    });
  });
}
