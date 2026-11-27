import 'package:material_ui/material_ui.dart';

class HearthColors extends ThemeExtension<HearthColors> {
  const HearthColors({
    required this.emberGlow,
    required this.success,
    required this.warning,
    required this.info,
  });

  /// Derives `info`, `condition`, `action` and `variable` from the scheme and `success`,
  /// so a palette change only has to be made in one place.
  factory HearthColors.fromScheme(
    ColorScheme scheme, {
    required Color emberGlow,
    required Color success,
    required Color warning,
  }) {
    return HearthColors(
      emberGlow: emberGlow,
      success: success,
      warning: warning,
      info: scheme.secondary,
    );
  }

  final Color emberGlow, success, warning, info;

  @override
  HearthColors copyWith({
    Color? emberGlow,
    Color? success,
    Color? warning,
    Color? info,
    Color? trigger,
    Color? condition,
    Color? action,
    Color? variable,
    Color? flowControl,
  }) {
    return HearthColors(
      emberGlow: emberGlow ?? this.emberGlow,
      success: success ?? this.success,
      warning: warning ?? this.warning,
      info: info ?? this.info,
    );
  }

  @override
  HearthColors lerp(HearthColors? other, double t) {
    if (other == null) return this;
    Color l(Color a, Color b) => Color.lerp(a, b, t)!;
    return HearthColors(
      emberGlow: l(emberGlow, other.emberGlow),
      success: l(success, other.success),
      warning: l(warning, other.warning),
      info: l(info, other.info),
    );
  }
}
