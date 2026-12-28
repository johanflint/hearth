import 'package:flutter/foundation.dart';

/// A source of devices, like Hue or Shelly.
@immutable
final class Integration {
  const Integration({required this.id, required this.name, required this.gateways});

  final String id;
  final String name;
  final List<Gateway> gateways;
}

/// The hub an integration talks to, like a Hue bridge.
@immutable
final class Gateway {
  const Gateway({
    required this.id,
    required this.name,
    required this.manufacturer,
    required this.modelId,
    required this.productName,
    this.softwareVersion,
    this.address,
  });

  final String id;
  final String name;
  final String manufacturer;
  final String modelId;
  final String productName;
  final String? softwareVersion;
  final String? address;
}
