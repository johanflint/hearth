import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/core/claim_json.dart';
import 'package:hearth_app/domain/claim.dart';
import 'package:logging/logging.dart';

// Round-trips through jsonDecode so the runtime types match what the API client produces
Claim? parse(Object? json) => claimFromJson(jsonDecode(jsonEncode(json)));

Map<String, Object?> claim(Map<String, Object?> origin) => {
  'origin': origin,
  'claimedAt': '2026-12-07T21:00:00Z',
};

void main() {
  group('claimFromJson', () {
    test('parses a claim by flows', () {
      final result = parse(
        claim({
          'type': 'flows',
          'flowIds': ['evening', 'away'],
        }),
      )!;

      expect(
        result.origin,
        isA<FlowsClaimOrigin>().having((o) => o.flowIds, 'flowIds', ['evening', 'away']),
      );
      expect(result.claimedAt, DateTime.utc(2026, 12, 7, 21));
    });

    test('parses an external claim', () {
      expect(parse(claim({'type': 'external'}))!.origin, isA<ExternalClaimOrigin>());
    });

    test('parses null as unclaimed', () {
      expect(parse(null), isNull);
    });

    test('falls back to unknown for an unrecognised origin and warns', () {
      final records = <LogRecord>[];
      Logger.root.level = Level.ALL;
      final subscription = Logger.root.onRecord.listen(records.add);
      addTearDown(subscription.cancel);

      final result = parse(claim({'type': 'schedule'}))!;

      expect(result.origin, isA<UnknownClaimOrigin>());
      expect(records.map((r) => (r.level, r.message)), [
        (Level.WARNING, 'Unknown claim origin "schedule"'),
      ]);
    });

    test('throws when a required field is missing', () {
      for (final field in ['origin', 'claimedAt']) {
        final json = claim({'type': 'external'})..remove(field);

        expect(() => parse(json), throwsA(isA<TypeError>()), reason: field);
      }
    });

    test('throws when the flows have no ids', () {
      expect(() => parse(claim({'type': 'flows'})), throwsA(isA<TypeError>()));
    });

    test('throws on a malformed timestamp', () {
      final json = claim({'type': 'external'})..['claimedAt'] = 'yesterday';

      expect(() => parse(json), throwsFormatException);
    });
  });
}
