import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/core/property_json.dart';
import 'package:hearth_app/domain/property.dart';
import 'package:hearth_app/domain/property_value.dart';

// Round-trips through jsonDecode so the runtime types match what the API client produces
Property parse(Map<String, Object?> json) =>
    propertyFromJson(jsonDecode(jsonEncode(json)) as Map<String, Object?>);

PropertyValue parseValue(Map<String, Object?> json) =>
    propertyValueFromJson(jsonDecode(jsonEncode(json)) as Map<String, Object?>);

void main() {
  group('propertyFromJson', () {
    test('parses a boolean property', () {
      final property = parse({
        'name': 'on',
        'propertyType': 'on',
        'readonly': false,
        'kind': 'boolean',
        'value': true,
      });

      expect(property, isA<BooleanProperty>());
      final boolean = property as BooleanProperty;
      expect(boolean.name, 'on');
      expect(boolean.type, PropertyType.on);
      expect(boolean.readonly, isFalse);
      expect(boolean.value, isTrue);
    });

    test('parses when the value last changed', () {
      final property = parse({
        'name': 'on',
        'propertyType': 'on',
        'readonly': false,
        'changedAt': '2026-12-07T21:00:00Z',
        'kind': 'boolean',
        'value': true,
      });

      expect(property.changedAt, DateTime.utc(2026, 12, 7, 21));
    });

    test('parses a property that has not changed yet', () {
      final withNull = parse({
        'name': 'on',
        'propertyType': 'on',
        'readonly': false,
        'changedAt': null,
        'kind': 'boolean',
        'value': true,
      });
      final withoutKey = parse({
        'name': 'on',
        'propertyType': 'on',
        'readonly': false,
        'kind': 'boolean',
        'value': true,
      });

      expect(withNull.changedAt, isNull);
      expect(withoutKey.changedAt, isNull);
    });

    test('parses a color property with a gamut', () {
      final property = parse({
        'name': 'color',
        'propertyType': 'color',
        'readonly': false,
        'kind': 'color',
        'xy': {'x': 0.5, 'y': 0.4},
        'gamut': {
          'red': {'x': 0.7, 'y': 0.3},
          'green': {'x': 0.17, 'y': 0.7},
          'blue': {'x': 0.13, 'y': 0.04},
        },
      });

      final color = property as ColorProperty;
      expect(color.type, PropertyType.color);
      expect((color.x, color.y), (0.5, 0.4));
      expect(color.gamut?.red, (x: 0.7, y: 0.3));
      expect(color.gamut?.green, (x: 0.17, y: 0.7));
      expect(color.gamut?.blue, (x: 0.13, y: 0.04));
    });

    test('parses a color property without a gamut', () {
      final withNull = parse({
        'name': 'color',
        'propertyType': 'color',
        'readonly': false,
        'kind': 'color',
        'xy': {'x': 1, 'y': 0},
        'gamut': null,
      });
      final withoutKey = parse({
        'name': 'color',
        'propertyType': 'color',
        'readonly': false,
        'kind': 'color',
        'xy': {'x': 1, 'y': 0},
      });

      expect((withNull as ColorProperty).gamut, isNull);
      expect((withoutKey as ColorProperty).gamut, isNull);
      expect(withNull.x, 1.0); // integers are widened to double
    });

    test('parses a date time property', () {
      final property = parse({
        'name': 'lastSeen',
        'propertyType': 'motionLastChanged',
        'readonly': true,
        'kind': 'dateTime',
        'value': '2026-12-01T13:47:21Z',
      });

      final dateTime = property as DateTimeProperty;
      expect(dateTime.type, PropertyType.motionLastChanged);
      expect(dateTime.value, DateTime.utc(2026, 12, 1, 13, 47, 21));
    });

    test('parses a date time property without a value', () {
      final property = parse({
        'name': 'lastSeen',
        'propertyType': 'motionLastChanged',
        'readonly': true,
        'kind': 'dateTime',
        'value': null,
      });

      expect((property as DateTimeProperty).value, isNull);
    });

    test('parses an enum property with its allowed values', () {
      final property = parse({
        'name': 'connectivity',
        'propertyType': 'connectivity',
        'readonly': true,
        'kind': 'enum',
        'value': 'connected',
        'allowedValues': ['connected', 'issues', 'disconnected', 'unknown'],
      });

      final enumValue = property as EnumValueProperty;
      expect(enumValue.value, 'connected');
      expect(enumValue.allowedValues, ['connected', 'issues', 'disconnected', 'unknown']);
      expect(() => enumValue.allowedValues.add('other'), throwsUnsupportedError);
    });

    test('parses an enum property without a value', () {
      final property = parse({
        'name': 'connectivity',
        'propertyType': 'connectivity',
        'readonly': true,
        'kind': 'enum',
        'value': null,
        'allowedValues': <String>[],
      });

      expect((property as EnumValueProperty).value, isNull);
      expect(property.allowedValues, isEmpty);
    });

    test('parses a number property with unit and range', () {
      final property = parse({
        'name': 'brightness',
        'propertyType': 'brightness',
        'readonly': false,
        'kind': 'number',
        'value': 72.5,
        'unit': 'percentage',
        'minimum': 0,
        'maximum': 100,
      });

      final number = property as NumberProperty;
      expect(number.type, PropertyType.brightness);
      expect(number.unit, Unit.percentage);
      expect(number.value, 72.5);
      expect(number.minimum, 0.0);
      expect(number.maximum, 100.0);
    });

    test('parses a number property without value and range', () {
      final property = parse({
        'name': 'temperature',
        'propertyType': 'temperature',
        'readonly': true,
        'kind': 'number',
        'value': null,
        'unit': 'degreesCelsius',
        'minimum': null,
        'maximum': null,
      });

      final number = property as NumberProperty;
      expect(number.unit, Unit.degreesCelsius);
      expect(number.value, isNull);
      expect(number.minimum, isNull);
      expect(number.maximum, isNull);
    });

    test('maps every known unit and falls back to none', () {
      Unit unitOf(Object? wireName) => (parse({
        'name': 'n',
        'propertyType': 'brightness',
        'readonly': true,
        'kind': 'number',
        'value': 1,
        'unit': wireName,
      }) as NumberProperty).unit;

      expect(unitOf('percentage'), Unit.percentage);
      expect(unitOf('lux'), Unit.lux);
      expect(unitOf('degreesCelsius'), Unit.degreesCelsius);
      expect(unitOf('kelvin'), Unit.kelvin);
      expect(unitOf('none'), Unit.none);
      expect(unitOf('parsecs'), Unit.none);
      expect(unitOf(null), Unit.none);
    });

    test('maps every property type by its wire name', () {
      for (final type in PropertyType.values.where((type) => type != PropertyType.unknown)) {
        final property = parse({
          'name': 'p',
          'propertyType': type.name,
          'readonly': true,
          'kind': 'boolean',
          'value': true,
        });

        expect(property.type, type);
      }
    });

    test('falls back to unknown for an unrecognised property type', () {
      final property = parse({
        'name': 'p',
        'propertyType': 'warpDrive',
        'readonly': true,
        'kind': 'boolean',
        'value': true,
      });

      expect(property.type, PropertyType.unknown);
    });

    test('throws for an unknown kind', () {
      expect(
        () => parse({'name': 'p', 'propertyType': 'on', 'readonly': true, 'kind': 'vector'}),
        throwsA(isA<FormatException>().having((e) => e.message, 'message', contains('vector'))),
      );
    });

    test('throws when a required field is missing', () {
      expect(
        () => parse({'propertyType': 'on', 'readonly': true, 'kind': 'boolean', 'value': true}),
        throwsA(isA<TypeError>()),
      );
      expect(
        () => parse({'name': 'on', 'propertyType': 'on', 'readonly': true, 'kind': 'boolean'}),
        throwsA(isA<TypeError>()),
      );
      expect(
        () => parse({'name': 'color', 'propertyType': 'color', 'readonly': false, 'kind': 'color'}),
        throwsA(isA<TypeError>()),
      );
    });

    test('throws when a gamut corner is incomplete', () {
      expect(
        () => parse({
          'name': 'color',
          'propertyType': 'color',
          'readonly': false,
          'kind': 'color',
          'xy': {'x': 0.5, 'y': 0.4},
          'gamut': {
            'red': {'x': 0.7, 'y': 0.3},
            'green': {'x': 0.17},
            'blue': {'x': 0.13, 'y': 0.04},
          },
        }),
        throwsA(isA<TypeError>()),
      );
    });
  });

  group('propertyValueFromJson', () {
    test('parses a boolean value', () {
      final value = parseValue({'kind': 'boolean', 'value': true});

      expect(value, isA<BooleanValue>().having((v) => v.value, 'value', isTrue));
    });

    test('parses a color value', () {
      final value = parseValue({
        'kind': 'color',
        'xy': {'x': 0.3, 'y': 0.4},
      });

      expect(value, isA<ColorValue>().having((v) => (v.x, v.y), 'xy', (0.3, 0.4)));
    });

    test('parses a date time value', () {
      final value = parseValue({'kind': 'dateTime', 'value': '2026-12-07T21:00:00Z'});

      expect(
        value,
        isA<DateTimeValue>().having((v) => v.value, 'value', DateTime.utc(2026, 12, 7, 21)),
      );
    });

    test('parses an enum value', () {
      final value = parseValue({'kind': 'enum', 'value': 'issues'});

      expect(value, isA<EnumValue>().having((v) => v.value, 'value', 'issues'));
    });

    test('parses integer and float number values', () {
      for (final number in [80, -2, 15.12]) {
        final value = parseValue({'kind': 'number', 'value': number});

        expect(
          value,
          isA<NumberValue>().having((v) => v.value, 'value', number),
          reason: '$number',
        );
      }
    });

    test('throws for an unknown kind', () {
      expect(
        () => parseValue({'kind': 'vector', 'value': 1}),
        throwsA(isA<FormatException>().having((e) => e.message, 'message', contains('vector'))),
      );
    });

    test('throws when the value is missing', () {
      expect(() => parseValue({'kind': 'boolean'}), throwsA(isA<TypeError>()));
    });
  });
}
