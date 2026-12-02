import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/property_key.dart';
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

  // The light's own color; null means the theme's primary. Make it legible in the widget.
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

  return DeviceRowModel(
    icon: Icons.lightbulb_outline,
    name: device.name,
    connectivity: connectivity,
    status: switch (connectivity) {
      .disconnected => 'Unreachable',
      .issues => 'Connection issues',
      _ when !isOn => 'Off',
      _ => 'On',
    },
    lit: isOn && connectivity != .disconnected,
  );
}
