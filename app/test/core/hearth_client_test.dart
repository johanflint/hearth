import 'dart:async';
import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/core/hearth_client.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/property.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:logging/logging.dart';

final baseUrl = Uri.parse('http://hearth.local:8080');

const lightJson = {
  'id': 'light-1',
  'type': 'light',
  'manufacturer': 'Signify',
  'modelId': 'LCA001',
  'productName': 'Hue color lamp',
  'name': 'OmniGlow',
  'claimable': true,
  'properties': [
    {'name': 'on', 'propertyType': 'on', 'readonly': false, 'kind': 'boolean', 'value': true},
  ],
};

const groupJson = {
  'id': 'group-1',
  'name': 'Living room',
  'deviceIds': ['light-1'],
  'revision': 1,
  'owner': 'hearth',
};

String sse(String event, Object data) => 'event: $event\ndata: ${jsonEncode(data)}\n\n';

String change(String deviceId, {bool value = true}) => sse(propertyChanged, {
  'deviceId': deviceId,
  'propertyId': 'on',
  'property': {
    'name': 'on',
    'propertyType': 'on',
    'readonly': false,
    'kind': 'boolean',
    'value': value,
  },
});

const snapshot = 'snapshot';
const propertyChanged = 'propertyChanged';

Stream<List<int>> bytes(Iterable<String> chunks) => Stream.fromIterable(chunks.map(utf8.encode));

HearthClient clientFor(
  Future<http.StreamedResponse> Function(http.BaseRequest request) handler, {
  Duration idleTimeout = const Duration(seconds: 45),
}) => HearthClient(
  baseUrl: baseUrl,
  token: 'secret',
  idleTimeout: idleTimeout,
  client: MockClient.streaming((request, _) => handler(request)),
);

HearthClient clientStreaming(Stream<List<int>> body, {Duration? idleTimeout}) => clientFor(
  (_) async => http.StreamedResponse(body, 200),
  idleTimeout: idleTimeout ?? const Duration(seconds: 45),
);

class _SpyClient extends http.BaseClient {
  bool closed = false;

  @override
  Future<http.StreamedResponse> send(http.BaseRequest request) => throw UnimplementedError();

  @override
  void close() => closed = true;
}

void main() {
  group('HearthClient.deviceEvents', () {
    test('requests the event stream with the bearer token', () async {
      late http.BaseRequest sent;
      final client = clientFor((request) async {
        sent = request;
        return http.StreamedResponse(const Stream.empty(), 200);
      });

      await client.deviceEvents().drain<void>();

      expect(sent.method, 'GET');
      expect(sent.url, Uri.parse('http://hearth.local:8080/api/devices/events'));
      expect(sent.headers['Authorization'], 'Bearer secret');
      expect(sent.headers['Accept'], 'text/event-stream');
    });

    test('parses a snapshot into devices', () async {
      final client = clientStreaming(
        bytes([
          sse(snapshot, {
            'devices': [lightJson],
          }),
        ]),
      );

      final events = await client.deviceEvents().toList();

      expect(events, hasLength(1));
      final devices = (events.single as DevicesSnapshot).devices;
      expect(devices.single.id, 'light-1');
      expect(devices.single.type, DeviceType.light);
    });

    test('parses an empty snapshot', () async {
      final client = clientStreaming(
        bytes([
          sse(snapshot, {'devices': <Object>[]}),
        ]),
      );

      final events = await client.deviceEvents().toList();

      expect((events.single as DevicesSnapshot).devices, isEmpty);
    });

    test('parses a property change', () async {
      final client = clientStreaming(
        bytes([
          sse(propertyChanged, {
            'deviceId': 'light-1',
            'propertyId': 'on',
            'property': {
              'name': 'on',
              'propertyType': 'on',
              'readonly': false,
              'kind': 'boolean',
              'value': false,
            },
          }),
        ]),
      );

      final events = await client.deviceEvents().toList();

      final change = events.single as DevicePropertyChanged;
      expect(change.deviceId, 'light-1');
      expect(change.property, isA<BooleanProperty>().having((p) => p.value, 'value', isFalse));
    });

    test('emits events in the order they arrive', () async {
      final client = clientStreaming(
        bytes([
          sse(snapshot, {
            'devices': [lightJson],
          }),
          change('a'),
          change('b'),
        ]),
      );

      final events = await client.deviceEvents().toList();

      expect(events, [
        isA<DevicesSnapshot>(),
        isA<DevicePropertyChanged>().having((e) => e.deviceId, 'deviceId', 'a'),
        isA<DevicePropertyChanged>().having((e) => e.deviceId, 'deviceId', 'b'),
      ]);
    });

    test('ignores keep-alive comments', () async {
      final client = clientStreaming(bytes([':\n\n', change('a'), ':\n\n']));

      final events = await client.deviceEvents().toList();

      expect(events, hasLength(1));
    });

    test('ignores events it does not know', () async {
      final client = clientStreaming(
        bytes([
          sse('somethingNew', {'x': 1}),
          change('a'),
        ]),
      );

      final events = await client.deviceEvents().toList();

      expect(events.single, isA<DevicePropertyChanged>());
    });

    test('reassembles an event split across chunks', () async {
      final text = change('light-1');
      final client = clientStreaming(
        bytes([text.substring(0, 10), text.substring(10, 30), text.substring(30)]),
      );

      final events = await client.deviceEvents().toList();

      expect((events.single as DevicePropertyChanged).deviceId, 'light-1');
    });

    test('reassembles a multi-byte character split across chunks', () async {
      final encoded = utf8.encode(
        sse(snapshot, {
          'devices': [
            {...lightJson, 'name': 'Café'},
          ],
        }),
      );
      final split = encoded.indexOf(0xC3) + 1; // between the two bytes of 'é'
      final client = clientStreaming(
        Stream.fromIterable([encoded.sublist(0, split), encoded.sublist(split)]),
      );

      final events = await client.deviceEvents().toList();

      expect((events.single as DevicesSnapshot).devices.single.name, 'Café');
    });

    test('accepts CRLF line endings', () async {
      final client = clientStreaming(bytes([change('a').replaceAll('\n', '\r\n')]));

      final events = await client.deviceEvents().toList();

      expect((events.single as DevicePropertyChanged).deviceId, 'a');
    });

    test('drops an event the connection ended in the middle of', () async {
      final client = clientStreaming(
        bytes([change('a'), 'event: propertyChanged\ndata: {"deviceId":"b"']),
      );

      final events = await client.deviceEvents().toList();

      expect(events, hasLength(1));
    });

    test('completes when the server closes the connection', () async {
      final client = clientStreaming(const Stream.empty());

      await expectLater(client.deviceEvents(), emitsDone);
    });

    test('throws a HearthClientException for a non-200 response', () async {
      final client = clientFor(
        (_) async => http.StreamedResponse(
          Stream.value(utf8.encode('invalid token')),
          401,
          reasonPhrase: 'Unauthorized',
        ),
      );

      await expectLater(
        client.deviceEvents(),
        emitsError(
          isA<HearthClientException>()
              .having((e) => e.statusCode, 'statusCode', 401)
              .having((e) => e.reasonPhrase, 'reasonPhrase', 'Unauthorized')
              .having((e) => e.body, 'body', 'invalid token'),
        ),
      );
    });

    test('propagates a failure to connect', () async {
      final client = clientFor((_) => throw http.ClientException('Connection refused'));

      await expectLater(client.deviceEvents(), emitsError(isA<http.ClientException>()));
    });

    test('skips an event with malformed data', () async {
      final client = clientStreaming(bytes(['event: snapshot\ndata: {oops\n\n', change('a')]));

      final events = await client.deviceEvents().toList();

      expect(events.single, isA<DevicePropertyChanged>());
    });

    test('skips an event with the wrong shape', () async {
      final client = clientStreaming(
        bytes([
          sse(propertyChanged, {'deviceId': 'a'}),
          change('b'),
        ]),
      );

      final events = await client.deviceEvents().toList();

      expect(events.single, isA<DevicePropertyChanged>().having((e) => e.deviceId, 'id', 'b'));
    });

    test('skips a malformed device but keeps the others in the snapshot', () async {
      final client = clientStreaming(
        bytes([
          sse(snapshot, {
            'devices': [
              {...lightJson}..remove('id'),
              lightJson,
            ],
          }),
        ]),
      );

      final events = await client.deviceEvents().toList();

      expect((events.single as DevicesSnapshot).devices.single.id, 'light-1');
    });

    test('skips a snapshot without devices', () async {
      final client = clientStreaming(bytes([sse(snapshot, <String, Object?>{}), change('a')]));

      final events = await client.deviceEvents().toList();

      expect(events.single, isA<DevicePropertyChanged>());
    });

    test('ignores an unknown event without data', () async {
      final client = clientStreaming(bytes(['event: ping\n\n', change('a')]));

      final events = await client.deviceEvents().toList();

      expect(events.single, isA<DevicePropertyChanged>());
    });

    test('skips a known event without data', () async {
      final client = clientStreaming(bytes(['event: snapshot\n\n', change('a')]));

      final events = await client.deviceEvents().toList();

      expect(events.single, isA<DevicePropertyChanged>());
    });

    test('joins multiple data lines with a newline', () async {
      final json = const JsonEncoder.withIndent('  ').convert({
        'devices': [lightJson],
      });
      final data = json.split('\n').map((line) => 'data: $line').join('\n');
      final client = clientStreaming(bytes(['event: snapshot\n$data\n\n']));

      final events = await client.deviceEvents().toList();

      expect((events.single as DevicesSnapshot).devices, hasLength(1));
    });

    test('accepts fields without a space after the colon', () async {
      final json = jsonEncode({'devices': <Object?>[]});
      final client = clientStreaming(bytes(['event:snapshot\ndata:$json\n\n']));

      final events = await client.deviceEvents().toList();

      expect(events.single, isA<DevicesSnapshot>());
    });

    test('times out when the connection goes silent', () async {
      final controller = StreamController<List<int>>();
      addTearDown(controller.close);
      final client = clientStreaming(
        controller.stream,
        idleTimeout: const Duration(milliseconds: 50),
      );

      final received = <DeviceEvent>[];
      final done = expectLater(
        client.deviceEvents().map((event) {
          received.add(event);
          return event;
        }),
        emitsInOrder([isA<DevicePropertyChanged>(), emitsError(isA<TimeoutException>())]),
      );
      controller.add(utf8.encode(change('a')));

      await done;
      expect(received, hasLength(1));
    });

    test('keep-alives hold off the idle timeout', () async {
      final controller = StreamController<List<int>>();
      final client = clientStreaming(
        controller.stream,
        idleTimeout: const Duration(milliseconds: 150),
      );

      final events = client.deviceEvents().toList();
      for (var i = 0; i < 4; i++) {
        controller.add(utf8.encode(':\n\n'));
        await Future<void>.delayed(const Duration(milliseconds: 60));
      }
      controller.add(utf8.encode(change('a')));
      await controller.close();

      expect(await events, hasLength(1));
    });
  });

  group('HearthClient.groups', () {
    test('requests the groups as JSON with the bearer token', () async {
      late http.BaseRequest sent;
      final client = clientFor((request) async {
        sent = request;
        return http.StreamedResponse(bytes(['{"groups":[]}']), 200);
      });

      await client.groups();

      expect(sent.method, 'GET');
      expect(sent.url, Uri.parse('http://hearth.local:8080/api/groups'));
      expect(sent.headers['Authorization'], 'Bearer secret');
      expect(sent.headers['Accept'], 'application/json');
    });

    test('parses the groups', () async {
      final client = clientStreaming(
        bytes([
          jsonEncode({
            'groups': [
              groupJson,
              {...groupJson, 'id': 'group-2', 'name': 'Kitchen', 'owner': 'integration'},
            ],
          }),
        ]),
      );

      final groups = await client.groups();

      expect(groups.map((g) => g.id), ['group-1', 'group-2']);
      expect(groups.first.deviceIds, {'light-1'});
    });

    test('parses an empty list', () async {
      final client = clientStreaming(bytes(['{"groups":[]}']));

      expect(await client.groups(), isEmpty);
    });

    test('decodes a multi-byte character split across chunks', () async {
      final json = jsonEncode({
        'groups': [
          {...groupJson, 'name': 'Café'},
        ],
      });
      final encoded = utf8.encode(json);
      final split = utf8.encode(json.substring(0, json.indexOf('é'))).length + 1;
      final client = clientStreaming(
        Stream.fromIterable([encoded.sublist(0, split), encoded.sublist(split)]),
      );

      final groups = await client.groups();

      expect(groups.single.name, 'Café');
    });

    test('throws a HearthClientException for a non-200 response', () async {
      final client = clientFor(
        (_) async => http.StreamedResponse(
          Stream.value(utf8.encode('missing permission')),
          403,
          reasonPhrase: 'Forbidden',
        ),
      );

      await expectLater(
        client.groups(),
        throwsA(
          isA<HearthClientException>()
              .having((e) => e.statusCode, 'statusCode', 403)
              .having((e) => e.reasonPhrase, 'reasonPhrase', 'Forbidden')
              .having((e) => e.body, 'body', 'missing permission'),
        ),
      );
    });

    test('propagates a failure to connect', () async {
      final client = clientFor((_) => throw http.ClientException('Connection refused'));

      await expectLater(client.groups(), throwsA(isA<http.ClientException>()));
    });

    test('times out when the response stalls', () async {
      final client = HearthClient(
        baseUrl: baseUrl,
        token: 'secret',
        requestTimeout: const Duration(milliseconds: 10),
        client: MockClient.streaming(
          (_, _) async => http.StreamedResponse(Stream<List<int>>.multi((_) {}), 200),
        ),
      );

      await expectLater(client.groups(), throwsA(isA<TimeoutException>()));
    });

    test('throws on a malformed body', () async {
      final client = clientStreaming(bytes(['{oops']));

      await expectLater(client.groups(), throwsA(isA<FormatException>()));
    });

    test('throws on a body without groups', () async {
      final client = clientStreaming(bytes(['{}']));

      await expectLater(client.groups(), throwsA(isA<TypeError>()));
    });
  });

  group('HearthClient.close', () {
    test('leaves an injected http client open', () {
      final spy = _SpyClient();

      HearthClient(baseUrl: baseUrl, token: 'secret', client: spy).close();

      expect(spy.closed, isFalse);
    });
  });

  group('HearthClient logging', () {
    late List<LogRecord> records;

    setUp(() {
      records = [];
      Logger.root.level = Level.ALL;
      final subscription = Logger.root.onRecord.listen(records.add);
      addTearDown(subscription.cancel);
    });

    test('logs the lifecycle and never the token', () async {
      final client = clientStreaming(
        bytes([
          sse(snapshot, {
            'devices': [lightJson],
          }),
          change('light-1'),
        ]),
      );

      await client.deviceEvents().drain<void>();

      expect(records.map((r) => r.message), [
        'Connecting to http://hearth.local:8080/api/devices/events...',
        'Connected, waiting for events',
        'Received a snapshot with 1 devices',
        'light-1 changed on',
        'Disconnected',
      ]);
      expect(records.any((r) => r.message.contains('secret')), isFalse);
    });

    test('logs retrieving the groups and never the token', () async {
      final client = clientStreaming(
        bytes([
          jsonEncode({
            'groups': [groupJson],
          }),
        ]),
      );

      await client.groups();

      expect(records.map((r) => r.message), [
        'Retrieving http://hearth.local:8080/api/groups...',
        'Retrieving http://hearth.local:8080/api/groups... OK, found 1 group(s)',
      ]);
      expect(records.any((r) => r.message.contains('secret')), isFalse);
    });

    test('warns about a skipped event with the error attached', () async {
      final client = clientStreaming(bytes(['event: snapshot\ndata: {oops\n\n']));

      await client.deviceEvents().drain<void>();

      final warning = records.singleWhere((r) => r.level == Level.WARNING);
      expect(warning.message, contains('{oops'));
      expect(warning.error, isA<FormatException>());
    });
  });
}
