import 'dart:async';
import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/core/device_repository.dart';
import 'package:hearth_app/core/hearth_client.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/property.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';

Map<String, Object?> deviceJson(String id) => {
  'id': id,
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

String propertyChanged(String deviceId, {required bool value}) =>
    'event: propertyChanged\ndata: ${jsonEncode({'deviceId': deviceId, 'propertyId': 'on', 'property': booleanJson(value)})}\n\n';

bool isOn(Device device) => (device.properties['on']! as BooleanProperty).value;

String snapshotOf(Iterable<String> ids) =>
    'event: snapshot\ndata: ${jsonEncode({
      'devices': [for (final id in ids) deviceJson(id)],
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

void main() {
  group('DeviceRepository.watch', () {
    test('emits the devices of a snapshot by id', () async {
      final repository = repositoryFor(Stream.value(snapshotOf(['a', 'b'])));

      final emitted = await repository.watch().toList();

      expect(emitted, hasLength(1));
      expect(emitted.single.keys, ['a', 'b']);
      expect(emitted.single['a']!.name, 'Light a');
      expect(emitted.single['a']!.type, DeviceType.light);
    });

    test('a later snapshot replaces the devices, dropping those that are gone', () async {
      final repository = repositoryFor(
        Stream.fromIterable([
          snapshotOf(['a', 'b']),
          snapshotOf(['b']),
        ]),
      );

      final emitted = await repository.watch().toList();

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

      final emitted = await repository.watch().toList();

      expect(emitted, hasLength(2));
      final [before, after] = emitted;
      expect(isOn(before['a']!), isFalse);
      expect(isOn(after['a']!), isTrue);
      expect(after['a']!.name, 'Light a');
      expect(after['b'], same(before['b']));
    });

    test('ignores a property change for an unknown device', () async {
      final repository = repositoryFor(
        Stream.fromIterable([
          snapshotOf(['a']),
          propertyChanged('x', value: true),
        ]),
      );

      final emitted = await repository.watch().toList();

      expect(emitted, hasLength(1));
    });

    test('ignores a property change before the first snapshot', () async {
      final repository = repositoryFor(Stream.value(propertyChanged('a', value: true)));

      expect(await repository.watch().toList(), isEmpty);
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
        emitsInOrder([isA<Map<String, Device>>(), emitsError(isA<ConnectionDropped>()), emitsDone]),
      );
    });
  });
}

class ConnectionDropped implements Exception {
  const ConnectionDropped();
}
