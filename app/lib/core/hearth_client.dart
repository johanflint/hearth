import 'dart:async';
import 'dart:convert';

import 'package:hearth_app/core/device_json.dart';
import 'package:hearth_app/core/group_json.dart';
import 'package:hearth_app/core/property_json.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/group.dart';
import 'package:hearth_app/domain/property.dart';
import 'package:http/http.dart' as http;
import 'package:logging/logging.dart';

final class HearthClient {
  HearthClient({
    required this.baseUrl,
    required this.token,
    http.Client? client,
    // The server sends a keep-alive every 15 seconds. Silence for longer means the connection is dead,
    // which a dropped Wi-Fi connection never reports by itself.
    this.idleTimeout = const Duration(seconds: 45),
    // Applies to every request except the event stream, which uses [idleTimeout].
    this.requestTimeout = const Duration(seconds: 10),
  }) : _client = client ?? http.Client(),
       _ownsClient = client == null;

  static final _log = Logger('HearthClient');

  final Uri baseUrl;
  final String token;
  final http.Client _client;
  final bool _ownsClient;
  final Duration idleTimeout;
  final Duration requestTimeout;

  Future<List<Group>> groups() => _groups().timeout(requestTimeout);

  Future<List<Group>> _groups() async {
    final request = http.Request('GET', baseUrl.resolve('/api/groups'))
      ..headers.addAll({..._headers, 'Accept': 'application/json'});
    _log.info('Retrieving ${request.url}...');

    final response = await _client.send(request);
    final body = await response.stream.bytesToString();
    if (response.statusCode != 200) {
      throw HearthClientException(response.statusCode, response.reasonPhrase, body);
    }

    final json = jsonDecode(body) as Map<String, Object?>;
    final groups = [
      for (final group in json['groups']! as List<Object?>)
        groupFromJson(group! as Map<String, Object?>),
    ];

    _log.info('Retrieving ${request.url}... OK, found ${groups.length} group(s)');
    return groups;
  }

  Stream<DeviceEvent> deviceEvents() async* {
    final request = http.Request('GET', baseUrl.resolve('/api/devices/events'))
      ..headers.addAll({..._headers, 'Accept': 'text/event-stream'});
    _log.info('Connecting to ${request.url}...');

    final response = await _client.send(request);
    if (response.statusCode != 200) {
      final body = await response.stream.bytesToString();
      throw HearthClientException(response.statusCode, response.reasonPhrase, body);
    }

    _log.info('Connected, waiting for events');
    final lines = response.stream
        .transform(utf8.decoder)
        .transform(const LineSplitter())
        .timeout(
          idleTimeout,
          onTimeout: (sink) =>
              sink.addError(TimeoutException('No data from the server for $idleTimeout')),
        );

    // Delegating with yield* passes a cancel straight on to the connection. An await for loop would
    // only notice it at the next event, which can be 45 seconds away.
    try {
      yield* lines.transform(_sseParser());
    } finally {
      _log.info('Disconnected');
    }
  }

  // Parses the stream according to https://html.spec.whatwg.org/multipage/server-sent-events.html
  StreamTransformer<String, DeviceEvent> _sseParser() {
    String? name;
    final data = <String>[];

    return StreamTransformer.fromHandlers(
      handleData: (line, sink) {
        if (line.isEmpty) {
          if (name != null || data.isNotEmpty) {
            final event = _parseEvent(name ?? 'message', data.join('\n'));
            if (event != null) {
              sink.add(event);
            }
          }
          name = null;
          data.clear();
          return;
        }

        final colon = line.indexOf(':');
        if (colon == 0) {
          return; // A keep-alive comment
        }

        // Per the spec a line without a colon is a field with an empty value, and only a single
        // space after the colon is dropped
        final field = colon == -1 ? line : line.substring(0, colon);
        final value = colon == -1 ? '' : line.substring(colon + 1).removePrefix(' ');
        switch (field) {
          case 'event':
            name = value;
          case 'data':
            data.add(value);
        }
      },
    );
  }

  Map<String, String> get _headers => {'Authorization': 'Bearer $token'};

  DeviceEvent? _parseEvent(String name, String data) {
    try {
      switch (name) {
        case 'snapshot':
          return _parseSnapshot(_decode(data));
        case 'propertyChanged':
          return _parsePropertyChanged(_decode(data));
        default:
          // Ignore events a newer server may send
          _log.fine('Ignoring unknown "$name" event');
          return null;
      }
    } catch (error, stackTrace) {
      _log.warning('Skipping malformed "$name" event: ${_preview(data)}', error, stackTrace);
      return null;
    }
  }

  Map<String, Object?> _decode(String data) => jsonDecode(data) as Map<String, Object?>;

  DevicesSnapshot _parseSnapshot(Map<String, Object?> json) {
    final devices = <Device>[];
    for (final device in json['devices']! as List<Object?>) {
      try {
        devices.add(deviceFromJson(device! as Map<String, Object?>));
      } catch (error, stackTrace) {
        _log.warning('Skipping malformed device in snapshot', error, stackTrace);
      }
    }
    _log.info('Received a snapshot with ${devices.length} devices');
    return DevicesSnapshot(devices);
  }

  DevicePropertyChanged _parsePropertyChanged(Map<String, Object?> json) {
    final event = DevicePropertyChanged(
      deviceId: json['deviceId']! as String,
      property: propertyFromJson(json['property']! as Map<String, Object?>),
    );
    _log.fine('${event.deviceId} changed ${event.property.name}');
    return event;
  }

  // Keeps a malformed payload recognisable without flooding the log
  String _preview(String data) => data.length <= 200 ? data : '${data.substring(0, 200)}…';

  /// Closes the underlying HTTP client, but only when this client created it.
  void close() {
    if (_ownsClient) {
      _client.close();
    }
  }
}

sealed class DeviceEvent {
  const DeviceEvent();
}

final class DevicesSnapshot extends DeviceEvent {
  const DevicesSnapshot(this.devices);

  final List<Device> devices;
}

final class DevicePropertyChanged extends DeviceEvent {
  const DevicePropertyChanged({required this.deviceId, required this.property});

  final String deviceId;
  final Property property;
}

class HearthClientException implements Exception {
  const HearthClientException(this.statusCode, this.reasonPhrase, this.body);

  final int statusCode;
  final String? reasonPhrase;
  final String body;

  @override
  String toString() => 'HearthClientException($statusCode $reasonPhrase): $body';
}

extension on String {
  String removePrefix(String prefix) => startsWith(prefix) ? substring(prefix.length) : this;
}
