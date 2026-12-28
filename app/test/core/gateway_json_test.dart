import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/core/gateway_json.dart';
import 'package:hearth_app/domain/integration.dart';

// Round-trips through jsonDecode so the runtime types match what the API client produces
Gateway parse(Map<String, Object?> json) =>
    gatewayFromJson(jsonDecode(jsonEncode(json)) as Map<String, Object?>);

const gatewayJson = {
  'id': 'bridge-1',
  'name': 'Hue Bridge',
  'manufacturer': 'Signify',
  'modelId': 'BSB002',
  'productName': 'Hue Bridge',
  'softwareVersion': '1.68.1968105020',
  'address': '192.168.1.2',
};

void main() {
  group('gatewayFromJson', () {
    test('parses the fields', () {
      final result = parse(gatewayJson);

      expect(result.id, 'bridge-1');
      expect(result.name, 'Hue Bridge');
      expect(result.manufacturer, 'Signify');
      expect(result.modelId, 'BSB002');
      expect(result.productName, 'Hue Bridge');
      expect(result.softwareVersion, '1.68.1968105020');
      expect(result.address, '192.168.1.2');
    });

    test('parses a gateway without software version and address', () {
      final result = parse(
        {...gatewayJson}
          ..remove('softwareVersion')
          ..remove('address'),
      );

      expect(result.softwareVersion, isNull);
      expect(result.address, isNull);
    });

    for (final field in ['id', 'name', 'manufacturer', 'modelId', 'productName']) {
      test('throws when $field is missing', () {
        expect(() => parse({...gatewayJson}..remove(field)), throwsA(isA<TypeError>()));
      });
    }
  });
}
