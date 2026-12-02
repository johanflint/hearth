import 'dart:math' as math;

import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/property.dart';
import 'package:hearth_app/domain/property_key.dart';
import 'package:hearth_app/features/devices/light_color.dart';
import 'package:hearth_app/features/devices/unit_extension.dart';
import 'package:material_ui/material_ui.dart';

@immutable
final class DeviceRowModel {
  const DeviceRowModel({
    required this.icon,
    required this.name,
    required this.connectivity,
    required this.status,
    this.tint,
    this.lit = false,
    this.trailing = const NoTrailing(),
  });

  final IconData icon;
  final String name;
  final Connectivity connectivity;
  final String status;

  // The color the light shows; null for white light, which uses the theme's primary.
  final Color? tint;
  final bool lit;
  final RowTrailing trailing;
}

@immutable
sealed class RowTrailing {
  const RowTrailing();
}

final class NoTrailing extends RowTrailing {
  const NoTrailing();
}

DeviceRowModel summarize(Device device) {
  return _light(device);
}

DeviceRowModel _light(Device device) {
  final isOn = device.property(PropertyKeys.on)?.value ?? false;
  final connectivity = device.connectivity;
  final temperature = device.property(PropertyKeys.colorTemperature);
  final color = device.property(PropertyKeys.color);

  final kelvin = temperature?.value;
  final showsColor = color != null && (kelvin == null || !isWhiteLight(color.x, color.y, kelvin));
  final lampColor = showsColor ? xyToColor(color.x, color.y, gamut: color.gamut) : null;

  final brightness = switch (device.property(PropertyKeys.brightness)) {
    NumberProperty(:final value?, :final unit) => '${math.max(1, value.round())}${unit.toLabel()}',
    _ => null,
  };
  final label = _lightLabel(lampColor, kelvin);
  final details = [?brightness, ?label];

  return DeviceRowModel(
    icon: Icons.lightbulb_outline,
    name: device.name,
    connectivity: connectivity,
    status: switch (connectivity) {
      .disconnected => 'Unreachable',
      .issues => 'Connection issues',
      _ when !isOn => 'Off',
      _ when details.isEmpty => 'On',
      _ => details.join(' · '),
    },
    tint: lampColor,
    lit: isOn && connectivity != .disconnected,
  );
}

// A shown colour is named by its hue. The temperature is only used for white light, as Hue
// doesn't update it while showing a colour.
String? _lightLabel(Color? lampColor, double? kelvin) => switch ((lampColor, kelvin)) {
  (final color?, _) => colorName(color),
  (null, final kelvin?) => colorTemperatureLabel(kelvin),
  _ => null,
};
