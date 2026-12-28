import 'package:flutter/foundation.dart';
import 'package:hearth_app/domain/claim.dart';
import 'package:hearth_app/domain/property.dart';

@immutable
class Device {
  const Device({
    required this.id,
    required this.integrationId,
    required this.type,
    required this.manufacturer,
    required this.modelId,
    required this.productName,
    required this.name,
    required this.claimable,
    required this.properties,
    this.lastSeen,
    this.claim,
  });

  final String id;
  final String? integrationId;
  final DeviceType type;
  final String manufacturer;
  final String modelId;
  final String productName;
  final String name;
  final bool claimable;
  final Map<String, Property> properties;
  final DateTime? lastSeen;
  final Claim? claim;

  Device withProperty(Property property) => Device(
    id: id,
    integrationId: integrationId,
    type: type,
    manufacturer: manufacturer,
    modelId: modelId,
    productName: productName,
    name: name,
    claimable: claimable,
    properties: {...properties, property.name: property},
    lastSeen: lastSeen,
    claim: claim,
  );

  Device withLastSeen(DateTime? lastSeen) => Device(
    id: id,
    integrationId: integrationId,
    type: type,
    manufacturer: manufacturer,
    modelId: modelId,
    productName: productName,
    name: name,
    claimable: claimable,
    properties: properties,
    lastSeen: lastSeen,
    claim: claim,
  );

  Device withClaim(Claim? claim) => Device(
    id: id,
    integrationId: integrationId,
    type: type,
    manufacturer: manufacturer,
    modelId: modelId,
    productName: productName,
    name: name,
    claimable: claimable,
    properties: properties,
    lastSeen: lastSeen,
    claim: claim,
  );
}

enum DeviceType { light, motionSensor, remote, contactSensor, smartSwitch, presenceSensor, unknown }
