import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/domain/property.dart';
import 'package:hearth_app/domain/property_value.dart';
import 'package:hearth_app/features/devices/property_extension.dart';

NumberProperty numberWith(double? value, Unit unit) =>
    NumberProperty(name: 'n', type: .brightness, readonly: true, unit: unit, value: value);

void main() {
  group('NumberPropertyFormat.format', () {
    test('formats its value with its unit', () {
      expect(numberWith(10.139, .lux).format(atLeast: 11, decimals: 2), '11 lx');
    });

    test('is null while the value is unknown', () {
      expect(numberWith(null, .percentage).format(), isNull);
    });
  });

  group('NumberValueFormat.format', () {
    test('writes a percentage and degrees without a space', () {
      expect(const NumberValue(72).format(.percentage), '72%');
      expect(const NumberValue(21).format(.degreesCelsius), '21°C');
    });

    test('writes other units after a space', () {
      expect(const NumberValue(2700).format(.kelvin), '2700 K');
      expect(const NumberValue(350).format(.lux), '350 lx');
    });

    test('writes a value without a unit as a bare number', () {
      expect(const NumberValue(3).format(.none), '3');
    });

    test('rounds to a whole number', () {
      expect(const NumberValue(21.5).format(.degreesCelsius), '22°C');
      expect(const NumberValue(0.4).format(.percentage), '0%');
    });

    test('rounds to at most the given decimals, without trailing zeros', () {
      expect(const NumberValue(10.139113857366794).format(.lux, decimals: 2), '10.14 lx');
      expect(const NumberValue(16.3).format(.degreesCelsius, decimals: 2), '16.3°C');
      expect(const NumberValue(72).format(.percentage, decimals: 2), '72%');
      expect(const NumberValue(0.999).format(.none, decimals: 2), '1');
    });

    test('shows at least the given minimum', () {
      expect(const NumberValue(0.4).format(.percentage, atLeast: 1), '1%');
      expect(const NumberValue(72).format(.percentage, atLeast: 1), '72%');
    });
  });
}
