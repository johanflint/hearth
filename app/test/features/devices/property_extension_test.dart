import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/domain/property.dart';
import 'package:hearth_app/features/devices/property_extension.dart';

NumberProperty numberWith(double? value, Unit unit) =>
    NumberProperty(name: 'n', type: .brightness, readonly: true, unit: unit, value: value);

void main() {
  group('NumberPropertyFormat.format', () {
    test('writes a percentage and degrees without a space', () {
      expect(numberWith(72, .percentage).format(), '72%');
      expect(numberWith(21, .degreesCelsius).format(), '21°C');
    });

    test('writes other units after a space', () {
      expect(numberWith(2700, .kelvin).format(), '2700 K');
      expect(numberWith(350, .lux).format(), '350 lx');
    });

    test('writes a value without a unit as a bare number', () {
      expect(numberWith(3, .none).format(), '3');
    });

    test('rounds to a whole number', () {
      expect(numberWith(21.5, .degreesCelsius).format(), '22°C');
      expect(numberWith(0.4, .percentage).format(), '0%');
    });

    test('rounds to at most the given decimals, without trailing zeros', () {
      expect(numberWith(10.139113857366794, .lux).format(decimals: 2), '10.14 lx');
      expect(numberWith(16.3, .degreesCelsius).format(decimals: 2), '16.3°C');
      expect(numberWith(72, .percentage).format(decimals: 2), '72%');
      expect(numberWith(0.999, .none).format(decimals: 2), '1');
    });

    test('shows at least the given minimum', () {
      expect(numberWith(0.4, .percentage).format(atLeast: 1), '1%');
      expect(numberWith(72, .percentage).format(atLeast: 1), '72%');
    });

    test('is null while the value is unknown', () {
      expect(numberWith(null, .percentage).format(), isNull);
    });
  });
}
