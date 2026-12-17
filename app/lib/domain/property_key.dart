import 'package:flutter/foundation.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/property.dart';

/// Pairs a [PropertyType] with the [Property] subclass the server sends for it.
@immutable
final class PropertyKey<P extends Property> {
  const PropertyKey(this.type);

  final PropertyType type;
}

/// Mirrors the server's pairing of property type and value kind. Keep in sync with the Rust side.
abstract final class PropertyKeys {
  static const batteryLevel = PropertyKey<NumberProperty>(.batteryLevel);
  static const batteryState = PropertyKey<EnumValueProperty>(.batteryState);
  static const brightness = PropertyKey<NumberProperty>(.brightness);
  static const button = PropertyKey<EnumValueProperty>(.button);
  static const buttonLastChanged = PropertyKey<DateTimeProperty>(.buttonLastChanged);
  static const color = PropertyKey<ColorProperty>(.color);
  static const colorTemperature = PropertyKey<NumberProperty>(.colorTemperature);
  static const contactSensor = PropertyKey<EnumValueProperty>(.contactSensor);
  static const contactSensorLastChanged = PropertyKey<DateTimeProperty>(.contactSensorLastChanged);
  static const connectivity = PropertyKey<EnumValueProperty>(.connectivity);
  static const enabled = PropertyKey<BooleanProperty>(.enabled);
  static const illuminance = PropertyKey<NumberProperty>(.illuminance);
  static const illuminanceLastChanged = PropertyKey<DateTimeProperty>(.illuminanceLastChanged);
  static const motion = PropertyKey<BooleanProperty>(.motion);
  static const motionLastChanged = PropertyKey<DateTimeProperty>(.motionLastChanged);
  static const motionSensitivity = PropertyKey<NumberProperty>(.motionSensitivity);
  static const on = PropertyKey<BooleanProperty>(.on);
  static const presence = PropertyKey<BooleanProperty>(.presence);
  static const tampered = PropertyKey<BooleanProperty>(.tampered);
  static const tamperedLastChanged = PropertyKey<DateTimeProperty>(.tamperedLastChanged);
  static const temperature = PropertyKey<NumberProperty>(.temperature);
  static const temperatureLastChanged = PropertyKey<DateTimeProperty>(.temperatureLastChanged);
}

enum Connectivity { connected, issues, disconnected, unknown }

extension DeviceProperties on Device {
  /// Null when the device lacks the property, or the server sent another kind than expected.
  P? property<P extends Property>(PropertyKey<P> key) =>
      properties.values.where((p) => p.type == key.type).whereType<P>().firstOrNull;

  Connectivity get connectivity {
    final connectivity = property(PropertyKeys.connectivity);
    if (connectivity == null) {
      return .unknown;
    }

    return Connectivity.values.asNameMap()[connectivity.value] ?? .unknown;
  }

  bool get isUnreachable => connectivity == .disconnected;
  bool get isReachable => !isUnreachable;
}
