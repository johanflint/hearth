import 'package:flutter/foundation.dart';

/// The bare value of a property, without its unit or gamut.
@immutable
sealed class PropertyValue {
  const PropertyValue();
}

final class BooleanValue extends PropertyValue {
  const BooleanValue(this.value);

  final bool value;
}

final class ColorValue extends PropertyValue {
  const ColorValue({required this.x, required this.y});

  /// CIE 1931 xy chromaticity
  final double x;
  final double y;
}

final class DateTimeValue extends PropertyValue {
  const DateTimeValue(this.value);

  final DateTime value;
}

final class EnumValue extends PropertyValue {
  const EnumValue(this.value);

  final String value;
}

final class NumberValue extends PropertyValue {
  const NumberValue(this.value);

  final double value;
}
