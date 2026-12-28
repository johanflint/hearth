import 'package:flutter/foundation.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/integration.dart';

/// The part of the server's store snapshot the app mirrors: the devices and the integrations
/// with their gateways, as the device events describe them.
@immutable
final class StoreSnapshot {
  const StoreSnapshot({this.devices = const {}, this.integrations = const {}});

  /// By id.
  final Map<String, Device> devices;

  /// By id.
  final Map<String, Integration> integrations;

  StoreSnapshot withDevice(Device device) =>
      StoreSnapshot(devices: {...devices, device.id: device}, integrations: integrations);
}
