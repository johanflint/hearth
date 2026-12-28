import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/core/integration_json.dart';
import 'package:hearth_app/domain/integration.dart';

// Round-trips through jsonDecode so the runtime types match what the API client produces
Integration parse(Map<String, Object?> json) =>
    integrationFromJson(jsonDecode(jsonEncode(json)) as Map<String, Object?>);

const gatewayJson = {
  'id': 'bridge-1',
  'name': 'Hue Bridge',
  'manufacturer': 'Signify',
  'modelId': 'BSB002',
  'productName': 'Hue Bridge',
};

const integrationJson = {
  'id': 'hue',
  'name': 'Hue',
  'gateways': [gatewayJson],
};

void main() {
  group('integrationFromJson', () {
    test('parses the fields', () {
      final result = parse(integrationJson);

      expect(result.id, 'hue');
      expect(result.name, 'Hue');
      expect(result.gateways.single.id, 'bridge-1');
    });

    test('parses an integration without gateways', () {
      expect(parse({...integrationJson, 'gateways': <Object?>[]}).gateways, isEmpty);
    });

    for (final field in ['id', 'name', 'gateways']) {
      test('throws when $field is missing', () {
        expect(() => parse({...integrationJson}..remove(field)), throwsA(isA<TypeError>()));
      });
    }

    test('throws when a gateway is malformed', () {
      final malformed = {...gatewayJson}..remove('id');

      expect(
        () => parse({
          ...integrationJson,
          'gateways': [malformed],
        }),
        throwsA(isA<TypeError>()),
      );
    });
  });
}
