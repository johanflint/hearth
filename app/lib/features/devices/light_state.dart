import 'dart:ui';

import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/property.dart';
import 'package:hearth_app/domain/property_key.dart';
import 'package:hearth_app/features/devices/light_color.dart';

class LightState {
  const LightState({
    required this.isOn,
    this.lastChanged,
    this.brightness,
    this.colorTemperature,
    this.color,
  });

  factory LightState.of(Device device) {
    final on = device.property(PropertyKeys.on);
    final colorTemperature = device.property(PropertyKeys.colorTemperature);
    final color = device.property(PropertyKeys.color);
    final kelvin = colorTemperature?.value;
    final showsColor = color != null && (kelvin == null || !isWhiteLight(color.x, color.y, kelvin));

    return LightState(
      isOn: on?.value ?? false,
      lastChanged: on?.changedAt,
      brightness: device.property(PropertyKeys.brightness),
      colorTemperature: colorTemperature,
      color: showsColor ? xyToColor(color.x, color.y, gamut: color.gamut) : null,
    );
  }

  final bool isOn;

  /// When the light was last turned on or off.
  final DateTime? lastChanged;

  final NumberProperty? brightness;
  final NumberProperty? colorTemperature;

  /// The color the lamp shows, or null while it shows white light.
  final Color? color;
}
