import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/domain/property.dart';
import 'package:hearth_app/features/devices/list/light_color.dart';

// Colours are stored as 8-bit channels, so HSL values don't survive the round trip exactly
const _tolerance = 0.01;

HSLColor hsl(Color color) => HSLColor.fromColor(color);

Color hue(double degrees, {double saturation = 1}) =>
    HSVColor.fromAHSV(1, degrees, saturation, 1).toColor();

// Philips Hue gamut B, whose green lies inside sRGB
const gamutB = Gamut(
  red: (x: 0.675, y: 0.322),
  green: (x: 0.409, y: 0.518),
  blue: (x: 0.167, y: 0.04),
);

void main() {
  group('legible', () {
    const nearBlack = Color(0xFF1F0E05);
    const nearWhite = Color(0xFFF0F8FC);

    test('lightens a near-black colour on dark surfaces', () {
      expect(hsl(legible(nearBlack, .dark)).lightness, closeTo(0.55, _tolerance));
    });

    test('darkens a near-white colour on dark surfaces', () {
      expect(hsl(legible(nearWhite, .dark)).lightness, closeTo(0.7, _tolerance));
    });

    test('lightens a near-black colour on light surfaces', () {
      expect(hsl(legible(nearBlack, .light)).lightness, closeTo(0.35, _tolerance));
    });

    test('darkens a near-white colour on light surfaces', () {
      expect(hsl(legible(nearWhite, .light)).lightness, closeTo(0.45, _tolerance));
    });

    test('keeps a colour that is already legible', () {
      const color = Color(0xFF66CC66);

      expect(hsl(legible(color, .dark)).lightness, closeTo(0.6, _tolerance));
    });

    test('keeps the hue and saturation', () {
      final input = hsl(nearBlack);
      final result = hsl(legible(nearBlack, .dark));

      expect(result.hue, closeTo(input.hue, 1));
      expect(result.saturation, closeTo(input.saturation, _tolerance));
    });
  });

  group('xyToColor', () {
    test('renders the sRGB red primary as red', () {
      final color = xyToColor(0.64, 0.33);

      expect(color.r, closeTo(1, _tolerance));
      expect(color.g, closeTo(0, _tolerance));
      expect(color.b, closeTo(0, _tolerance));
    });

    test('renders the D65 white point as white', () {
      final color = xyToColor(0.3127, 0.3290);

      expect(color.r, closeTo(1, _tolerance));
      expect(color.g, closeTo(1, _tolerance));
      expect(color.b, closeTo(1, _tolerance));
    });

    test('keeps a point inside the gamut', () {
      expect(xyToColor(0.4, 0.4, gamut: gamutB), xyToColor(0.4, 0.4));
    });

    test('moves a point outside the gamut to the nearest point the lamp can render', () {
      final clamped = xyToColor(0.3, 0.6, gamut: gamutB);

      expect(clamped, xyToColor(gamutB.green.x, gamutB.green.y));
      expect(clamped, isNot(xyToColor(0.3, 0.6)));
    });

    test('is white for a y of zero', () {
      expect(xyToColor(0.3, 0), const Color(0xFFFFFFFF));
    });
  });

  group('colorName', () {
    test('names each hue', () {
      expect(colorName(hue(0)), 'red');
      expect(colorName(hue(30)), 'orange');
      expect(colorName(hue(55)), 'yellow');
      expect(colorName(hue(120)), 'green');
      expect(colorName(hue(180)), 'teal');
      expect(colorName(hue(220)), 'blue');
      expect(colorName(hue(270)), 'purple');
      expect(colorName(hue(320)), 'pink');
    });

    test('wraps red around the colour wheel', () {
      expect(colorName(hue(350)), 'red');
    });

    test('is null for a pale colour', () {
      expect(colorName(hue(220, saturation: 0.1)), isNull);
    });

    test('names a colour just above the paleness cutoff', () {
      expect(colorName(hue(220, saturation: 0.2)), 'blue');
    });
  });

  group('colorTemperatureLabel', () {
    test('names each range from its lower bound', () {
      expect(colorTemperatureLabel(2499), 'candlelight');
      expect(colorTemperatureLabel(2500), 'warm white');
      expect(colorTemperatureLabel(3199), 'warm white');
      expect(colorTemperatureLabel(3200), 'neutral white');
      expect(colorTemperatureLabel(4499), 'neutral white');
      expect(colorTemperatureLabel(4500), 'cool white');
      expect(colorTemperatureLabel(5499), 'cool white');
      expect(colorTemperatureLabel(5500), 'daylight');
    });
  });

  group('isWhiteLight', () {
    test('is true for a point on the black body curve at that temperature', () {
      expect(isWhiteLight(0.4599, 0.4106, 2700), isTrue);
      expect(isWhiteLight(0.3135, 0.3237, 6500), isTrue);
    });

    test('is false for a saturated colour', () {
      expect(isWhiteLight(0.675, 0.322, 2700), isFalse);
    });

    test('is false for a white of another temperature', () {
      expect(isWhiteLight(0.3135, 0.3237, 2700), isFalse);
    });
  });
}
