import 'package:hearth_app/core/gateway_json.dart';
import 'package:hearth_app/domain/integration.dart';

Integration integrationFromJson(Map<String, Object?> json) => Integration(
  id: json['id']! as String,
  name: json['name']! as String,
  gateways: (json['gateways']! as List<Object?>)
      .map((gateway) => gatewayFromJson(gateway as Map<String, Object?>))
      .toList(),
);
