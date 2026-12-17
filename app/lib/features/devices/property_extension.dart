import 'dart:math' as math;

import 'package:hearth_app/domain/property.dart';
import 'package:hearth_app/features/devices/unit_extension.dart';

extension NumberPropertyFormat on NumberProperty {
  /// Returns the value with its unit, spaced as usually written: 72%, 2800 K, 21°C.
  /// Rounded to at most [decimals] decimals, and never below [atLeast]. Null while the value is
  /// unknown.
  String? format({double? atLeast, int decimals = 0}) {
    if (value case final value?) {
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
    return null;
  }
}
