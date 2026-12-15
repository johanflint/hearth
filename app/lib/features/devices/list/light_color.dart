import 'dart:math' as math;

import 'package:flutter/widgets.dart';
import 'package:hearth_app/domain/property.dart';

typedef _Point = ({double x, double y});

/// Converts a CIE 1931 xy chromaticity to the sRGB colour a lamp shows, at full brightness.
/// The xy is first moved into the lamp's [gamut], as Hue lamps can't render anything outside it.
Color xyToColor(double x, double y, {Gamut? gamut}) {
  final (x: cx, y: cy) = gamut == null ? (x: x, y: y) : _clampToGamut((x: x, y: y), gamut);
  if (cy <= 0) {
    return const Color(0xFFFFFFFF);
  }

  // Brightness is a separate property, so Y is 1. The matrix is the standard XYZ to sRGB one, as
  // Hue's own matrix is for a wide gamut display.
  final bigX = cx / cy;
  final bigZ = (1 - cx - cy) / cy;

  var r = bigX * 3.2406 - 1.5372 - bigZ * 0.4986;
  var g = -bigX * 0.9689 + 1.8758 + bigZ * 0.0415;
  var b = bigX * 0.0557 - 0.2040 + bigZ * 1.0570;

  r = math.max(r, 0);
  g = math.max(g, 0);
  b = math.max(b, 0);
  final largest = math.max(r, math.max(g, b));
  if (largest > 1) {
    r /= largest;
    g /= largest;
    b /= largest;
  }

  return Color.from(alpha: 1, red: _gamma(r), green: _gamma(g), blue: _gamma(b));
}

double _gamma(double linear) =>
    linear <= 0.0031308 ? 12.92 * linear : 1.055 * math.pow(linear, 1 / 2.4) - 0.055;

_Point _clampToGamut(_Point p, Gamut gamut) {
  final Gamut(:red, :green, :blue) = gamut;

  double cross(_Point a, _Point b) => a.x * b.y - a.y * b.x;
  _Point sub(_Point a, _Point b) => (x: a.x - b.x, y: a.y - b.y);

  final v1 = sub(green, red);
  final v2 = sub(blue, red);
  final q = sub(p, red);
  final s = cross(q, v2) / cross(v1, v2);
  final t = cross(v1, q) / cross(v1, v2);
  if (s >= 0 && t >= 0 && s + t <= 1) {
    return p;
  }

  _Point closestOnSegment(_Point a, _Point b) {
    final ab = sub(b, a);
    final length = ab.x * ab.x + ab.y * ab.y;
    final along = (((p.x - a.x) * ab.x + (p.y - a.y) * ab.y) / length).clamp(0.0, 1.0);
    return (x: a.x + ab.x * along, y: a.y + ab.y * along);
  }

  double distance(_Point a) => math.sqrt(math.pow(p.x - a.x, 2) + math.pow(p.y - a.y, 2));

  return [
    closestOnSegment(red, green),
    closestOnSegment(green, blue),
    closestOnSegment(blue, red),
  ].reduce((a, b) => distance(a) <= distance(b) ? a : b);
}

/// A rough name for a colour, from its hue. Null for pale colours, which have no hue to name.
String? colorName(Color color) {
  final hsv = HSVColor.fromColor(color);
  if (hsv.saturation < 0.15) {
    return null;
  }

  return switch (hsv.hue) {
    < 15 || >= 345 => 'red',
    < 40 => 'orange',
    < 70 => 'yellow',
    < 160 => 'green',
    < 195 => 'teal',
    < 255 => 'blue',
    < 290 => 'purple',
    _ => 'pink',
  };
}

/// Keeps the hue and saturation but moves the lightness into a range that stays visible against
/// the surfaces of [brightness], as a lamp's real colour can be near-black or near-white.
Color legible(Color color, Brightness brightness) {
  final hsl = HSLColor.fromColor(color);
  final (min, max) = switch (brightness) {
    .dark => (0.55, 0.7),
    .light => (0.35, 0.45),
  };

  return hsl.withLightness(hsl.lightness.clamp(min, max)).toColor();
}

/// The usual lighting-industry names. The boundaries are a design choice.
String colorTemperatureLabel(double kelvin) => switch (kelvin) {
  < 2500 => 'candlelight',
  < 3200 => 'warm white',
  < 4500 => 'neutral white',
  < 5500 => 'cool white',
  _ => 'daylight',
};

/// Whether a lamp that reports chromaticity [x], [y] is showing white light at [kelvin].
///
/// The server has no colour mode and Hue reports the xy of a colour temperature too, so the
/// two are told apart by how close the xy lies to the black body curve at that temperature.
bool isWhiteLight(double x, double y, double kelvin) {
  final white = _planckianLocus(kelvin);
  final distance = math.sqrt(math.pow(x - white.x, 2) + math.pow(y - white.y, 2));
  return distance < 0.03;
}

// Kim et al. cubic spline approximation of the black body curve, valid for 1667 K to 25000 K
_Point _planckianLocus(double kelvin) {
  final t = kelvin.clamp(1667.0, 25000.0);
  final t2 = t * t;
  final t3 = t2 * t;

  final x = t <= 4000
      ? -0.2661239e9 / t3 - 0.2343589e6 / t2 + 0.8776956e3 / t + 0.179910
      : -3.0258469e9 / t3 + 2.1070379e6 / t2 + 0.2226347e3 / t + 0.240390;
  final y = switch (t) {
    <= 2222 => -1.1063814 * x * x * x - 1.34811020 * x * x + 2.18555832 * x - 0.20219683,
    <= 4000 => -0.9549476 * x * x * x - 1.37418593 * x * x + 2.09137015 * x - 0.16748867,
    _ => 3.0817580 * x * x * x - 5.87338670 * x * x + 3.75112997 * x - 0.37001483,
  };

  return (x: x, y: y);
}
