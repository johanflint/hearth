import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/core/group_json.dart';
import 'package:hearth_app/domain/group.dart';
import 'package:hearth_app/domain/owner.dart';
import 'package:logging/logging.dart';

// Round-trips through jsonDecode so the runtime types match what the API client produces
Group parse(Map<String, Object?> json) =>
    groupFromJson(jsonDecode(jsonEncode(json)) as Map<String, Object?>);

Map<String, Object?> groupWith({
  List<String> deviceIds = const ['light-1', 'light-2'],
  String owner = 'hearth',
}) => {
  'id': 'group-1',
  'name': 'Living room',
  'deviceIds': deviceIds,
  'revision': 3,
  'owner': owner,
};

void main() {
  group('groupFromJson', () {
    test('parses the fields', () {
      final result = parse(groupWith());

      expect(result.id, 'group-1');
      expect(result.name, 'Living room');
      expect(result.deviceIds, {'light-1', 'light-2'});
      expect(result.revision, 3);
      expect(result.owner, Owner.hearth);
    });

    test('parses a group without devices', () {
      expect(parse(groupWith(deviceIds: [])).deviceIds, isEmpty);
    });

    test('parses a group owned by an integration', () {
      expect(parse(groupWith(owner: 'integration')).owner, Owner.integration);
    });

    test('parses a revision beyond 32 bits', () {
      final result = parse({...groupWith(), 'revision': 1 << 40});

      expect(result.revision, 1 << 40);
    });

    for (final field in ['id', 'name', 'deviceIds', 'revision']) {
      test('throws when $field is missing', () {
        expect(() => parse({...groupWith()}..remove(field)), throwsA(isA<TypeError>()));
      });
    }

    test('throws when a device id is not a string', () {
      expect(
        () => parse({
          ...groupWith(),
          'deviceIds': [1],
        }),
        throwsA(isA<TypeError>()),
      );
    });
  });

  group('groupFromJson logging', () {
    late List<LogRecord> records;

    setUp(() {
      records = [];
      Logger.root.level = Level.ALL;
      final subscription = Logger.root.onRecord.listen(records.add);
      addTearDown(subscription.cancel);
    });

    test('warns about an unknown owner and falls back to integration', () {
      final result = parse(groupWith(owner: 'martian'));

      expect(result.owner, Owner.integration);
      final warning = records.single;
      expect(warning.level, Level.WARNING);
      expect(warning.message, 'Unknown owner "martian"');
    });

    test('logs nothing for a known owner', () {
      parse(groupWith());
      parse(groupWith(owner: 'integration'));

      expect(records, isEmpty);
    });
  });
}
