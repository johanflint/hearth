import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/property.dart';
import 'package:hearth_app/domain/property_key.dart';

class MotionSensorState {
  const MotionSensorState({
    this.motion,
    this.lastChanged,
    this.temperature,
    this.illuminance,
    this.batteryLevel,
  });

  factory MotionSensorState.of(Device device) => MotionSensorState(
    motion: device.property(PropertyKeys.motion)?.value,
    lastChanged: device.property(PropertyKeys.motionLastChanged)?.value,
    temperature: device.property(PropertyKeys.temperature),
    illuminance: device.property(PropertyKeys.illuminance),
    batteryLevel: device.property(PropertyKeys.batteryLevel),
  );

  /// Null until the sensor has reported.
  final bool? motion;

  /// When the motion reading last changed, as reported by the sensor.
  final DateTime? lastChanged;
  final NumberProperty? temperature;
  final NumberProperty? illuminance;
  final NumberProperty? batteryLevel;
}
