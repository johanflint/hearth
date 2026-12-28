import 'package:hearth_app/domain/integration.dart';

Gateway gatewayFromJson(Map<String, Object?> json) => Gateway(
  id: json['id']! as String,
  name: json['name']! as String,
  manufacturer: json['manufacturer']! as String,
  modelId: json['modelId']! as String,
  productName: json['productName']! as String,
  softwareVersion: json['softwareVersion'] as String?,
  address: json['address'] as String?,
);
