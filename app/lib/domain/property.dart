import 'package:flutter/foundation.dart';

@immutable
sealed class Property {
  const Property({required this.name, required this.type, required this.readonly, this.changedAt});

  final String name;
  final PropertyType type;
  final bool readonly;

  final DateTime? changedAt;
}

enum PropertyType {
  batteryLevel,
  batteryState,
  brightness,
  button,
  buttonLastChanged,
  color,
  colorTemperature,
  contactSensor,
  contactSensorLastChanged,
  connectivity,
  enabled,
  illuminance,
  illuminanceLastChanged,
  motion,
  motionLastChanged,
  motionSensitivity,
  on,
  presence,
  tampered,
  tamperedLastChanged,
  temperature,
  temperatureLastChanged,
  unknown,
}

final class BooleanProperty extends Property {
  const BooleanProperty({
    required super.name,
    required super.type,
    required super.readonly,
    super.changedAt,
    required this.value,
  });

  final bool value;
}

final class ColorProperty extends Property {
  const ColorProperty({
    required super.name,
    required super.type,
    required super.readonly,
    super.changedAt,
    required this.x,
    required this.y,
    this.gamut,
  });

  /// CIE 1931 xy chromaticity
  final double x;
  final double y;

  /// Colours the bulb can render; null when the device doesn't report one
  final Gamut? gamut;
}

@immutable
final class Gamut {
  const Gamut({required this.red, required this.green, required this.blue});

  final ({double x, double y}) red;
  final ({double x, double y}) green;
  final ({double x, double y}) blue;
}

final class DateTimeProperty extends Property {
  const DateTimeProperty({
    required super.name,
    required super.type,
    required super.readonly,
    super.changedAt,
    required this.value,
  });

  final DateTime? value;
}

final class EnumValueProperty extends Property {
  const EnumValueProperty({
    required super.name,
    required super.type,
    required super.readonly,
    super.changedAt,
    required this.value,
    required this.allowedValues,
  });

  final String? value;
  final List<String> allowedValues;
}

final class NumberProperty extends Property {
  const NumberProperty({
    required super.name,
    required super.type,
    required super.readonly,
    super.changedAt,
    required this.unit,
    required this.value,
    this.minimum,
    this.maximum,
  });

  final Unit unit;
  final double? value;
  final double? minimum;
  final double? maximum;
}

enum Unit { percentage, lux, degreesCelsius, kelvin, none }
