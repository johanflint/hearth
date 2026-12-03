import 'package:flutter/foundation.dart';
import 'package:hearth_app/domain/property.dart';

@immutable
class Device {
  const Device({
    required this.id,
    required this.type,
    required this.manufacturer,
    required this.modelId,
    required this.productName,
    required this.name,
    required this.claimable,
    required this.properties,
  });

  final String id;
  final DeviceType type;
  final String manufacturer;
  final String modelId;
  final String productName;
  final String name;
  final bool claimable;
  final Map<String, Property> properties;

  Device withProperty(Property property) => Device(
    id: id,
    type: type,
    manufacturer: manufacturer,
    modelId: modelId,
    productName: productName,
    name: name,
    claimable: claimable,
    properties: {...properties, property.name: property},
  );
}

enum DeviceType { light, motionSensor, remote, contactSensor, smartSwitch, presenceSensor, unknown }
