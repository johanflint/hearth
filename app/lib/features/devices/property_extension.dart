import 'dart:math' as math;

import 'package:hearth_app/domain/property.dart';
import 'package:hearth_app/domain/property_value.dart';
import 'package:hearth_app/features/devices/unit_extension.dart';

extension NumberPropertyFormat on NumberProperty {
  /// Returns the value formatted as [NumberValueFormat.format] does, or null while it is unknown.
  String? format({double? atLeast, int decimals = 0}) => switch (value) {
    final value? => NumberValue(value).format(unit, atLeast: atLeast, decimals: decimals),
    null => null,
  };
}

extension NumberValueFormat on NumberValue {
  /// Returns the value with [unit], spaced as usually written: 72%, 2800 K, 21°C.
  /// Rounded to at most [decimals] decimals, and never below [atLeast].
  String format(Unit unit, {double? atLeast, int decimals = 0}) {
    final rounded = double.parse(
      (atLeast == null ? value : math.max(atLeast, value)).toStringAsFixed(decimals),
    );
    final number = rounded == rounded.truncateToDouble() ? rounded.toInt() : rounded;
    return switch (unit) {
      .percentage || .degreesCelsius => '$number${unit.toLabel()}',
      .none => '$number',
      _ => '$number ${unit.toLabel()}',
    };
  }
}
