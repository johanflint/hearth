import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/property.dart';
import 'package:hearth_app/domain/property_key.dart';

class ContactSensorState {
  const ContactSensorState({this.contact, this.lastChanged, this.tampered, this.batteryLevel});

  factory ContactSensorState.of(Device device) => ContactSensorState(
    contact: device.property(PropertyKeys.contactSensor)?.value,
    lastChanged: device.property(PropertyKeys.contactSensorLastChanged)?.value,
    tampered: device.property(PropertyKeys.tampered)?.value,
    batteryLevel: device.property(PropertyKeys.batteryLevel),
  );

  /// 'open' or 'closed', null until the sensor has reported.
  final String? contact;

  /// When the contact reading last changed, as reported by the sensor.
  final DateTime? lastChanged;

  /// Null for sensors without tamper detection.
  final bool? tampered;

  final NumberProperty? batteryLevel;

  /// False until the sensor has reported.
  bool get isOpen => contact == 'open';
}
