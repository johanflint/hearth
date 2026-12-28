import 'package:hearth_app/core/claim_json.dart';
import 'package:hearth_app/core/property_json.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:logging/logging.dart';

final _log = Logger('hearth.core.device_json');

Device deviceFromJson(Map<String, Object?> json) {
  final properties = [
    for (final property in json['properties']! as List<Object?>)
      propertyFromJson(property! as Map<String, Object?>),
  ];
  return Device(
    id: json['id']! as String,
    integrationId: json['integrationId'] as String?,
    type: _deviceType(json['type']),
    manufacturer: json['manufacturer']! as String,
    modelId: json['modelId']! as String,
    productName: json['productName']! as String,
    name: json['name']! as String,
    claimable: json['claimable']! as bool,
    properties: {for (final property in properties) property.name: property},
    lastSeen: DateTime.tryParse(json['lastSeen'] as String? ?? ''),
    claim: claimFromJson(json['claim']),
  );
}

DeviceType _deviceType(Object? wireName) => switch (wireName) {
  'switch' => .smartSwitch,
  'light' => .light,
  'motionSensor' => .motionSensor,
  'remote' => .remote,
  'contactSensor' => .contactSensor,
  'presenceSensor' => .presenceSensor,
  _ => _unknownType(wireName),
};

DeviceType _unknownType(Object? wireName) {
  _log.warning('Unknown device type "$wireName"');
  return .unknown;
}
