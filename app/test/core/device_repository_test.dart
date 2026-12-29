import 'dart:async';
import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/core/device_repository.dart';
import 'package:hearth_app/core/hearth_client.dart';
import 'package:hearth_app/domain/claim.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/property.dart';
import 'package:hearth_app/domain/store_snapshot.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';

Map<String, Object?> deviceJson(String id) => {
  'id': id,
  'integrationId': 'hue',
  'type': 'light',
  'manufacturer': 'Signify',
  'modelId': 'LCA001',
  'productName': 'Hue color lamp',
  'name': 'Light $id',
  'claimable': true,
  'properties': [booleanJson(false)],
};

Map<String, Object?> booleanJson(bool value) => {
  'name': 'on',
  'propertyType': 'on',
  'readonly': false,
  'kind': 'boolean',
  'value': value,
};

String propertyChanged(String deviceId, {required bool value, String? lastSeen}) =>
    'event: propertyChanged\ndata: ${jsonEncode({'deviceId': deviceId, 'propertyId': 'on', 'property': booleanJson(value), 'lastSeen': lastSeen})}\n\n';

String claimChanged(String deviceId, {required bool claimed}) =>
    'event: claimChanged\ndata: ${jsonEncode({'deviceId': deviceId, 'claim': claimed ? externalClaimJson : null})}\n\n';

String deviceSeen(String deviceId, {required String lastSeen}) =>
    'event: deviceSeen\ndata: ${jsonEncode({'deviceId': deviceId, 'lastSeen': lastSeen})}\n\n';

const externalClaimJson = {
  'origin': {'type': 'external'},
  'claimedAt': '2026-12-07T21:00:00Z',
};

bool isOn(Device device) => (device.properties['on']! as BooleanProperty).value;

/// A snapshot with a device per id, and an integration per id.
String snapshotOf(Iterable<String> ids, {Iterable<String> integrationIds = const []}) =>
    'event: snapshot\ndata: ${jsonEncode({
      'devices': [for (final id in ids) deviceJson(id)],
      'integrations': [
        for (final id in integrationIds) {'id': id, 'name': 'Integration $id', 'gateways': <Object?>[]},
      ],
    })}\n\n';

DeviceRepository repositoryFor(Stream<String> body, {int status = 200}) => DeviceRepository(
  HearthClient(
    baseUrl: Uri.parse('http://hearth.local:8080'),
    token: 'secret',
    client: MockClient.streaming(
      (_, _) async => http.StreamedResponse(body.map(utf8.encode), status),
    ),
  ),
);

/// The devices of every snapshot the repository emits.
Future<List<Map<String, Device>>> devicesOf(DeviceRepository repository) async => [
  for (final snapshot in await repository.watch().toList()) snapshot.devices,
];

void main() {
  group('DeviceRepository.watch', () {
    test('emits the devices of a snapshot by id', () async {
      final repository = repositoryFor(Stream.value(snapshotOf(['a', 'b'])));

      final emitted = await devicesOf(repository);

      expect(emitted, hasLength(1));
      expect(emitted.single.keys, ['a', 'b']);
      expect(emitted.single['a']!.name, 'Light a');
      expect(emitted.single['a']!.type, DeviceType.light);
    });

    test('emits the integrations of a snapshot by id', () async {
      final repository = repositoryFor(
        Stream.value(snapshotOf(['a'], integrationIds: ['shelly', 'hue'])),
      );

      final snapshot = (await repository.watch().toList()).single;

      expect(snapshot.integrations.keys, ['shelly', 'hue']);
      expect(snapshot.integrations['hue']!.name, 'Integration hue');
    });

    test('a later snapshot replaces the integrations', () async {
      final repository = repositoryFor(
        Stream.fromIterable([
          snapshotOf(['a'], integrationIds: ['hue']),
          snapshotOf(['a']),
        ]),
      );

      final emitted = await repository.watch().toList();

      expect(emitted.last.integrations, isEmpty);
    });

    test('keeps the integrations when a device changes', () async {
      final repository = repositoryFor(
        Stream.fromIterable([
          snapshotOf(['a'], integrationIds: ['hue']),
          propertyChanged('a', value: true),
          claimChanged('a', claimed: true),
        ]),
      );

      final [snapshot, propertyChange, claimChange] = await repository.watch().toList();

      expect(propertyChange.integrations, same(snapshot.integrations));
      expect(claimChange.integrations, same(snapshot.integrations));
    });

    test('a later snapshot replaces the devices, dropping those that are gone', () async {
      final repository = repositoryFor(
        Stream.fromIterable([
          snapshotOf(['a', 'b']),
          snapshotOf(['b']),
        ]),
      );

      final emitted = await devicesOf(repository);

      expect(emitted.map((devices) => devices.keys.toList()), [
        ['a', 'b'],
        ['b'],
      ]);
    });

    test('applies a property change to its device only', () async {
      final repository = repositoryFor(
        Stream.fromIterable([
          snapshotOf(['a', 'b']),
          propertyChanged('a', value: true),
        ]),
      );

      final emitted = await devicesOf(repository);

      expect(emitted, hasLength(2));
      final [before, after] = emitted;
      expect(isOn(before['a']!), isFalse);
      expect(isOn(after['a']!), isTrue);
      expect(after['a']!.name, 'Light a');
      expect(after['b'], same(before['b']));
    });

    test('updates when the device was last seen with a property change', () async {
      final repository = repositoryFor(
        Stream.fromIterable([
          snapshotOf(['a']),
          propertyChanged('a', value: true, lastSeen: '2026-12-07T21:00:00Z'),
        ]),
      );

      final emitted = await devicesOf(repository);

      expect(emitted.first['a']!.lastSeen, isNull);
      expect(emitted.last['a']!.lastSeen, DateTime.utc(2026, 12, 7, 21));
    });

    test('keeps when the device was last seen when its claim changes', () async {
      final repository = repositoryFor(
        Stream.fromIterable([
          snapshotOf(['a']),
          propertyChanged('a', value: true, lastSeen: '2026-12-07T21:00:00Z'),
          claimChanged('a', claimed: true),
        ]),
      );

      final emitted = await devicesOf(repository);

      expect(emitted.last['a']!.lastSeen, DateTime.utc(2026, 12, 7, 21));
    });

    test('updates when the device was last seen without a property change', () async {
      final repository = repositoryFor(
        Stream.fromIterable([
          snapshotOf(['a', 'b']),
          claimChanged('a', claimed: true),
          deviceSeen('a', lastSeen: '2026-12-07T21:00:00Z'),
        ]),
      );

      final emitted = await devicesOf(repository);

      final [_, before, after] = emitted;
      expect(after['a']!.lastSeen, DateTime.utc(2026, 12, 7, 21));
      expect(after['a']!.properties, before['a']!.properties);
      expect(after['a']!.claim, before['a']!.claim);
      expect(after['b'], same(before['b']));
    });

    test('ignores that an unknown device was seen', () async {
      final repository = repositoryFor(
        Stream.fromIterable([
          snapshotOf(['a']),
          deviceSeen('x', lastSeen: '2026-12-07T21:00:00Z'),
        ]),
      );

      final emitted = await devicesOf(repository);

      expect(emitted, hasLength(1));
    });

    test('ignores a property change for an unknown device', () async {
      final repository = repositoryFor(
        Stream.fromIterable([
          snapshotOf(['a']),
          propertyChanged('x', value: true),
        ]),
      );

      final emitted = await devicesOf(repository);

      expect(emitted, hasLength(1));
    });

    test('ignores a property change before the first snapshot', () async {
      final repository = repositoryFor(Stream.value(propertyChanged('a', value: true)));

      expect(await repository.watch().toList(), isEmpty);
    });

    test('applies a claim to its device only', () async {
      final repository = repositoryFor(
        Stream.fromIterable([
          snapshotOf(['a', 'b']),
          claimChanged('a', claimed: true),
        ]),
      );

      final emitted = await devicesOf(repository);

      expect(emitted, hasLength(2));
      final [before, after] = emitted;
      expect(before['a']!.claim, isNull);
      expect(after['a']!.claim?.origin, isA<ExternalClaimOrigin>());
      expect(after['a']!.properties, before['a']!.properties);
      expect(after['b'], same(before['b']));
    });

    test('releases a claim', () async {
      final repository = repositoryFor(
        Stream.fromIterable([
          snapshotOf(['a']),
          claimChanged('a', claimed: true),
          claimChanged('a', claimed: false),
        ]),
      );

      final emitted = await devicesOf(repository);

      expect(emitted.last['a']!.claim, isNull);
    });

    test('keeps the claim when a property changes', () async {
      final repository = repositoryFor(
        Stream.fromIterable([
          snapshotOf(['a']),
          claimChanged('a', claimed: true),
          propertyChanged('a', value: true),
        ]),
      );

      final emitted = await devicesOf(repository);

      expect(emitted.last['a']!.claim, isNotNull);
    });

    test('ignores a claim change for an unknown device', () async {
      final repository = repositoryFor(
        Stream.fromIterable([
          snapshotOf(['a']),
          claimChanged('x', claimed: true),
        ]),
      );

      final emitted = await devicesOf(repository);

      expect(emitted, hasLength(1));
    });

    test('emits nothing for an empty stream', () async {
      final repository = repositoryFor(const Stream.empty());

      expect(await repository.watch().toList(), isEmpty);
    });

    test('closes the connection when cancelled while idle', () async {
      final released = Completer<void>();
      final body = StreamController<String>(onCancel: released.complete);
      addTearDown(body.close);
      final repository = repositoryFor(body.stream);
      final emitted = Completer<void>();

      final subscription = repository.watch().listen((_) => emitted.complete());
      body.add(snapshotOf(['a']));
      await emitted.future;
      await Future<void>.delayed(Duration.zero); // Let it go back to waiting for the next event
      unawaited(subscription.cancel());

      // Without the fix this only completes at the next event, so it times out
      await released.future.timeout(const Duration(seconds: 1));
    });

    test('ends with the error when the connection fails', () async {
      final repository = repositoryFor(const Stream.empty(), status: 503);

      await expectLater(repository.watch(), emitsError(isA<HearthClientException>()));
    });

    test('ends with the error when the connection drops mid-stream', () async {
      Stream<String> body() async* {
        yield snapshotOf(['a']);
        throw const ConnectionDropped();
      }

      final repository = repositoryFor(body());

      await expectLater(
        repository.watch(),
        emitsInOrder([isA<StoreSnapshot>(), emitsError(isA<ConnectionDropped>()), emitsDone]),
      );
    });
  });
}

class ConnectionDropped implements Exception {
  const ConnectionDropped();
}
