import 'dart:math' as math;

import 'package:collection/collection.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/property.dart';
import 'package:hearth_app/domain/property_key.dart';
import 'package:hearth_app/features/devices/connectivity_dot.dart';
import 'package:hearth_app/features/devices/list/date_time_extension.dart';
import 'package:hearth_app/features/devices/list/light_color.dart';
import 'package:hearth_app/features/devices/list/unit_extension.dart';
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

DeviceRowModel summarize(Device device, {required DateTime now}) => switch (device.type) {
  .light => _light(device),
  .motionSensor => _motionSensor(device, now),
  .remote => _remote(device, now),
  .contactSensor => _contactSensor(device, now),
  .smartSwitch => _smartSwitch(device),
  .presenceSensor => _presenceSensor(device),
  .unknown => _unknown(device),
};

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
    status:
        _warning(device) ??
        switch ((isOn, details)) {
          (false, _) => 'Off',
          (_, []) => 'On',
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

DeviceRowModel _motionSensor(Device device, DateTime now) {
  final connectivity = device.connectivity;
  final motion = connectivity == .disconnected ? null : device.property(PropertyKeys.motion)?.value;
  final motionLastChanged = device.property(PropertyKeys.motionLastChanged)?.value;
  final since = _since(motionLastChanged, now);

  return DeviceRowModel(
    icon: motion == true ? Icons.directions_run_outlined : Icons.directions_walk_outlined,
    name: device.name,
    connectivity: connectivity,
    status:
        _warning(device) ??
        switch (motion) {
          true => 'Motion$since',
          false => 'No motion$since',
          null => 'No reading',
        },
  );
}

DeviceRowModel _remote(Device device, DateTime now) {
  final connectivity = device.connectivity;
  final lastUsed = device.properties.values
      .where((p) => p.type == .buttonLastChanged)
      .whereType<DateTimeProperty>()
      .map((p) => p.value)
      .nonNulls
      .maxOrNull;

  return DeviceRowModel(
    icon: Icons.settings_remote_outlined,
    name: device.name,
    connectivity: connectivity,
    status:
        _warning(device) ??
        switch (lastUsed) {
          (final used?) => 'Used · ${used.timeAgo(now)}',
          _ => 'Never used',
        },
  );
}

DeviceRowModel _contactSensor(Device device, DateTime now) {
  final connectivity = device.connectivity;
  final contact = connectivity == .disconnected
      ? null
      : device.property(PropertyKeys.contactSensor)?.value;
  final lastUsed = device.property(PropertyKeys.contactSensorLastChanged)?.value;
  final since = _since(lastUsed, now);

  return DeviceRowModel(
    icon: Icons.door_front_door_outlined,
    name: device.name,
    connectivity: connectivity,
    status:
        _warning(device) ??
        switch (contact) {
          'closed' => 'Closed$since',
          'open' => 'Open$since',
          _ => 'No reading',
        },
  );
}

DeviceRowModel _smartSwitch(Device device) {
  final connectivity = device.connectivity;
  final channels = device.properties.values
      .where((p) => p.type == .on)
      .whereType<BooleanProperty>()
      .toList();
  final onCount = channels.where((p) => p.value).length;
  final isOn = onCount > 0 && connectivity != .disconnected;

  return DeviceRowModel(
    icon: isOn ? Icons.toggle_on_outlined : Icons.toggle_off_outlined,
    name: device.name,
    connectivity: connectivity,
    status:
        _warning(device) ??
        switch (onCount) {
          0 => 'Off',
          _ when onCount == channels.length => 'On',
          _ => '$onCount of ${channels.length} on',
        },
    lit: isOn,
  );
}

DeviceRowModel _presenceSensor(Device device) {
  final connectivity = device.connectivity;
  final zones = device.properties.values
      .where((p) => p.type == .presence)
      .whereType<BooleanProperty>()
      .toList();
  final occupied = connectivity == .disconnected ? 0 : zones.where((p) => p.value).length;

  return DeviceRowModel(
    icon: Icons.sensor_occupied_outlined,
    name: device.name,
    connectivity: connectivity,
    status:
        _warning(device) ??
        switch (occupied) {
          0 => 'No presence',
          _ when occupied == zones.length => 'Presence',
          _ => 'Presence · $occupied of ${zones.length} zones',
        },
  );
}

DeviceRowModel _unknown(Device device) => DeviceRowModel(
  icon: Icons.devices_other_outlined,
  name: device.name,
  connectivity: device.connectivity,
  status: _warning(device) ?? device.productName,
);

String? _warning(Device device) => _connectivityWarning(device) ?? _batteryWarning(device);

String? _connectivityWarning(Device device) => switch (device.connectivity) {
  .disconnected || .issues => device.connectivity.label,
  _ => null,
};

String? _batteryWarning(Device device) {
  final state = device.property(PropertyKeys.batteryState)?.value;
  final level = device.property(PropertyKeys.batteryLevel)?.value;
  return switch (state) {
    'low' || 'critical' => 'Battery $state${level == null ? '' : ' · ${level.round()}%'}',
    _ => null,
  };
}

String? _since(DateTime? lastUsed, DateTime now) {
  return switch (lastUsed) {
    final changed? => ' · ${changed.timeAgo(now)}',
    null => '',
  };
}
