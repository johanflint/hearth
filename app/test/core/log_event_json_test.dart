import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/core/log_event_json.dart';
import 'package:hearth_app/domain/log_event.dart';
import 'package:hearth_app/domain/property_value.dart';

// Round-trips through jsonDecode so the runtime types match what the API client produces
LogEvent? parse(Map<String, Object?> json) =>
    logEventFromJson(jsonDecode(jsonEncode(json)) as Map<String, Object?>);

const propertyChanged = {
  'id': 7,
  'at': '2026-12-07T21:00:00Z',
  'type': 'propertyChanged',
  'deviceId': 'light-1',
  'propertyId': 'brightness',
  'oldValue': {'kind': 'number', 'value': 40},
  'newValue': {'kind': 'number', 'value': 80},
  'initiatedBy': {'type': 'hearth', 'dispatchId': '01939e6a-0000-7000-8000-000000000000'},
};

const commandFailed = {
  'id': 8,
  'at': '2026-12-07T21:00:00Z',
  'type': 'commandFailed',
  'deviceId': 'light-1',
  'dispatchId': '01939e6a-0000-7000-8000-000000000000',
  'integration': 'hue',
  'reason': 'timeout',
  'detail': 'no response in 5s',
};

void main() {
  group('logEventFromJson', () {
    test('parses a property change', () {
      final event = parse(propertyChanged)! as PropertyChangedEvent;

      expect(event.id, 7);
      expect(event.at, DateTime.utc(2026, 12, 7, 21));
      expect(event.deviceId, 'light-1');
      expect(event.propertyName, 'brightness');
      expect(event.oldValue, isA<NumberValue>().having((v) => v.value, 'value', 40));
      expect(event.newValue, isA<NumberValue>().having((v) => v.value, 'value', 80));
      expect(event.initiatedBy, InitiatedBy.hearth);
    });

    test('parses a property change without an old value', () {
      final event = parse({...propertyChanged, 'oldValue': null})! as PropertyChangedEvent;

      expect(event.oldValue, isNull);
    });

    test('parses a property change to no value', () {
      final event = parse({...propertyChanged, 'newValue': null})! as PropertyChangedEvent;

      expect(event.newValue, isNull);
    });

    test('throws for a property change with an untyped value', () {
      expect(() => parse({...propertyChanged, 'newValue': '80'}), throwsA(isA<TypeError>()));
    });

    test('parses who initiated a property change', () {
      for (final (wireName, initiatedBy) in [
        ('external', InitiatedBy.external),
        ('device', InitiatedBy.device),
      ]) {
        final event =
            parse({
                  ...propertyChanged,
                  'initiatedBy': {'type': wireName},
                })!
                as PropertyChangedEvent;

        expect(event.initiatedBy, initiatedBy, reason: wireName);
      }
    });

    test('throws for an unknown initiatedBy', () {
      expect(
        () => parse({
          ...propertyChanged,
          'initiatedBy': {'type': 'robot'},
        }),
        throwsA(isA<FormatException>().having((e) => e.message, 'message', contains('robot'))),
      );
    });

    test('parses a command failure', () {
      final event = parse(commandFailed)! as CommandFailedEvent;

      expect(event.id, 8);
      expect(event.at, DateTime.utc(2026, 12, 7, 21));
      expect(event.deviceId, 'light-1');
      expect(event.integration, 'hue');
      expect(event.reason, FailureReason.timeout);
      expect(event.detail, 'no response in 5s');
    });

    test('parses every failure reason', () {
      for (final (wireName, reason) in [
        ('timeout', FailureReason.timeout),
        ('unreachable', FailureReason.unreachable),
        ('rateLimited', FailureReason.rateLimited),
        ('rejected', FailureReason.rejected),
      ]) {
        final event = parse({...commandFailed, 'reason': wireName})! as CommandFailedEvent;

        expect(event.reason, reason, reason: wireName);
      }
    });

    test('falls back to unknown for an unrecognised failure reason', () {
      final event = parse({...commandFailed, 'reason': 'overheated'})! as CommandFailedEvent;

      expect(event.reason, FailureReason.unknown);
    });

    test('parses a flow failure', () {
      final event =
          parse({
                'id': 9,
                'at': '2026-12-07T21:00:00Z',
                'type': 'flowFailed',
                'flowId': 'night',
                'trigger': {'type': 'schedule'},
                'detail': 'broken',
              })!
              as FlowFailedEvent;

      expect(event.id, 9);
      expect(event.at, DateTime.utc(2026, 12, 7, 21));
      expect(event.flowId, 'night');
      expect(event.detail, 'broken');
    });

    test('returns null for an unknown type', () {
      expect(parse({'id': 10, 'at': '2026-12-07T21:00:00Z', 'type': 'flowStarted'}), isNull);
    });

    test('throws for a missing field', () {
      expect(() => parse({...commandFailed}..remove('detail')), throwsA(isA<TypeError>()));
    });
  });
}
