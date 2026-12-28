import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/core/device_json.dart';
import 'package:hearth_app/domain/claim.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/property.dart';
import 'package:logging/logging.dart';

// Round-trips through jsonDecode so the runtime types match what the API client produces
Device parse(Map<String, Object?> json) =>
    deviceFromJson(jsonDecode(jsonEncode(json)) as Map<String, Object?>);

Map<String, Object?> device({
  String type = 'light',
  bool claimable = false,
  List<Object?> properties = const [],
  String? lastSeen,
  Map<String, Object?>? claim,
}) => {
  'id': 'device-1',
  'integrationId': 'hue',
  'type': type,
  'manufacturer': 'Signify',
  'modelId': 'LCA001',
  'productName': 'Hue color lamp',
  'name': 'OmniGlow',
  'claimable': claimable,
  'properties': properties,
  'lastSeen': lastSeen,
  'claim': claim,
};

Map<String, Object?> booleanProperty(String name, {required bool value}) => {
  'name': name,
  'propertyType': 'on',
  'readonly': false,
  'kind': 'boolean',
  'value': value,
};

void main() {
  group('deviceFromJson', () {
    test('parses the basic fields', () {
      final result = parse(device(claimable: true));

      expect(result.id, 'device-1');
      expect(result.type, DeviceType.light);
      expect(result.manufacturer, 'Signify');
      expect(result.modelId, 'LCA001');
      expect(result.productName, 'Hue color lamp');
      expect(result.name, 'OmniGlow');
      expect(result.claimable, isTrue);
      expect(result.properties, isEmpty);
      expect(result.lastSeen, isNull);
      expect(result.claim, isNull);
    });

    test('parses when the device was last seen', () {
      final result = parse(device(lastSeen: '2026-12-07T21:00:00Z'));

      expect(result.lastSeen, DateTime.utc(2026, 12, 7, 21));
    });

    test('has no last seen when the field is absent', () {
      expect(parse(device()..remove('lastSeen')).lastSeen, isNull);
    });

    test('parses the claim', () {
      final result = parse(
        device(
          claim: {
            'origin': {'type': 'external'},
            'claimedAt': '2026-12-07T21:00:00Z',
          },
        ),
      );

      expect(result.claim?.origin, isA<ExternalClaimOrigin>());
    });

    test('parses a device without an integration', () {
      final json = device()..['integrationId'] = null;

      expect(parse(json).integrationId, isNull);
    });

    test('has no claim when the field is absent', () {
      expect(parse(device()..remove('claim')).claim, isNull);
    });

    test('indexes the properties by name', () {
      final result = parse(
        device(
          properties: [
            booleanProperty('on', value: true),
            {
              'name': 'brightness',
              'propertyType': 'brightness',
              'readonly': false,
              'kind': 'number',
              'value': 50,
              'unit': 'percentage',
              'minimum': 0,
              'maximum': 100,
            },
          ],
        ),
      );

      expect(result.properties.keys, ['on', 'brightness']);
      expect(result.properties['on'], isA<BooleanProperty>());
      expect(result.properties['brightness'], isA<NumberProperty>());
    });

    test('maps every device type by its wire name', () {
      const wireNames = {
        'light': DeviceType.light,
        'motionSensor': DeviceType.motionSensor,
        'remote': DeviceType.remote,
        'contactSensor': DeviceType.contactSensor,
        'switch': DeviceType.smartSwitch,
        'presenceSensor': DeviceType.presenceSensor,
      };

      for (final MapEntry(key: wireName, value: type) in wireNames.entries) {
        expect(parse(device(type: wireName)).type, type, reason: wireName);
      }
    });

    test('falls back to unknown for an unrecognised device type', () {
      expect(parse(device(type: 'toaster')).type, DeviceType.unknown);
    });

    test('warns about an unrecognised device type', () {
      final records = <LogRecord>[];
      Logger.root.level = Level.ALL;
      final subscription = Logger.root.onRecord.listen(records.add);
      addTearDown(subscription.cancel);

      parse(device(type: 'toaster'));

      expect(records.map((r) => (r.level, r.message)), [
        (Level.WARNING, 'Unknown device type "toaster"'),
      ]);
    });

    test('logs nothing for a recognised device type', () {
      final records = <LogRecord>[];
      Logger.root.level = Level.ALL;
      final subscription = Logger.root.onRecord.listen(records.add);
      addTearDown(subscription.cancel);

      parse(device());

      expect(records, isEmpty);
    });

    test('throws when a required field is missing', () {
      for (final field in [
        'id',
        'manufacturer',
        'modelId',
        'productName',
        'name',
        'claimable',
        'properties',
      ]) {
        final json = device()..remove(field);

        expect(() => parse(json), throwsA(isA<TypeError>()), reason: field);
      }
    });

    test('propagates a malformed property', () {
      final json = device(
        properties: [
          {'name': 'p', 'propertyType': 'on', 'readonly': true, 'kind': 'vector'},
        ],
      );

      expect(() => parse(json), throwsFormatException);
    });
  });
}
