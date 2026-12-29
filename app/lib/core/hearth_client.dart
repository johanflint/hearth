import 'dart:async';
import 'dart:convert';

import 'package:hearth_app/core/claim_json.dart';
import 'package:hearth_app/core/device_json.dart';
import 'package:hearth_app/core/group_json.dart';
import 'package:hearth_app/core/integration_json.dart';
import 'package:hearth_app/core/log_event_json.dart';
import 'package:hearth_app/core/property_json.dart';
import 'package:hearth_app/core/server_sent_events.dart';
import 'package:hearth_app/domain/claim.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/group.dart';
import 'package:hearth_app/domain/integration.dart';
import 'package:hearth_app/domain/log_event.dart';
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

  Future<void> releaseClaim(String deviceId) => _releaseClaim(deviceId).timeout(requestTimeout);

  Future<void> _releaseClaim(String deviceId) async {
    final request = http.Request(
      'DELETE',
      baseUrl.resolve('/api/devices/${Uri.encodeComponent(deviceId)}/claim'),
    )..headers.addAll(_headers);
    _log.info('Releasing the claim of $deviceId...');

    final response = await _client.send(request);
    final body = await response.stream.bytesToString();
    if (response.statusCode != 204) {
      throw HearthClientException(response.statusCode, response.reasonPhrase, body);
    }
  }

  Stream<DeviceEvent> deviceEvents() =>
      _serverSentEvents(baseUrl.resolve('/api/devices/events'))
          .expand((event) => [?_parseEvent(event.name, event.data)]);

  DeviceEvent? _parseEvent(String name, String data) {
    try {
      switch (name) {
        case 'snapshot':
          return _parseSnapshot(_decode(data));
        case 'propertyChanged':
          return _parsePropertyChanged(_decode(data));
        case 'claimChanged':
          return _parseClaimChanged(_decode(data));
        case 'deviceSeen':
          return _parseDeviceSeen(_decode(data));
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

  DevicesSnapshot _parseSnapshot(Map<String, Object?> json) {
    final devices = <Device>[];
    for (final device in json['devices']! as List<Object?>) {
      try {
        devices.add(deviceFromJson(device! as Map<String, Object?>));
      } catch (error, stackTrace) {
        _log.warning('Skipping malformed device in snapshot', error, stackTrace);
      }
    }
    final integrations = <Integration>[];
    for (final integration in json['integrations']! as List<Object?>) {
      try {
        integrations.add(integrationFromJson(integration as Map<String, Object?>));
      } catch (error, stackTrace) {
        _log.warning('Skipping malformed integration in snapshot', error, stackTrace);
      }
    }

    _log.info(
      'Received a snapshot with ${devices.length} devices and ${integrations.length} integrations',
    );
    return DevicesSnapshot(devices, integrations);
  }

  DevicePropertyChanged _parsePropertyChanged(Map<String, Object?> json) {
    final event = DevicePropertyChanged(
      deviceId: json['deviceId']! as String,
      property: propertyFromJson(json['property']! as Map<String, Object?>),
      lastSeen: DateTime.tryParse(json['lastSeen'] as String? ?? ''),
    );
    _log.fine('${event.deviceId} changed ${event.property.name}');
    return event;
  }

  DeviceClaimChanged _parseClaimChanged(Map<String, Object?> json) {
    final event = DeviceClaimChanged(
      deviceId: json['deviceId']! as String,
      claim: claimFromJson(json['claim']),
    );
    _log.fine('${event.deviceId} ${event.claim == null ? 'was released' : 'was claimed'}');
    return event;
  }

  DeviceSeen _parseDeviceSeen(Map<String, Object?> json) {
    final event = DeviceSeen(
      deviceId: json['deviceId']! as String,
      lastSeen: DateTime.parse(json['lastSeen']! as String),
    );
    _log.fine('${event.deviceId} was seen at ${event.lastSeen}');
    return event;
  }

  /// The device's events before [before], newest first.
  Future<EventLogPage> eventLog({required String deviceId, int? before, int limit = 50}) =>
      _eventLog(deviceId, before, limit).timeout(requestTimeout);

  Future<EventLogPage> _eventLog(String deviceId, int? before, int limit) async {
    final url = baseUrl.resolveUri(
      Uri(
        path: '/api/eventlog',
        queryParameters: {'deviceId': deviceId, 'before': ?before?.toString(), 'limit': '$limit'},
      ),
    );
    final request = http.Request('GET', url)
      ..headers.addAll({..._headers, 'Accept': 'application/json'});
    _log.info('Retrieving ${request.url}...');

    final response = await _client.send(request);
    final body = await response.stream.bytesToString();
    if (response.statusCode != 200) {
      throw HearthClientException(response.statusCode, response.reasonPhrase, body);
    }

    final json = jsonDecode(body) as Map<String, Object?>;
    final events = [
      for (final event in json['events']! as List<Object?>) ?_parseLogEvent(jsonEncode(event)),
    ];

    _log.info('Retrieving ${request.url}... OK, found ${events.length} event(s)');
    return EventLogPage(events: events, nextBefore: json['nextBefore'] as int?);
  }

  /// The device's events after [lastEventId], oldest first. Without one it starts now.
  Stream<LogEvent> eventLogEvents({required String deviceId, int? lastEventId}) =>
      _serverSentEvents(
        baseUrl.resolveUri(
          Uri(path: '/api/eventlog/events', queryParameters: {'deviceId': deviceId}),
        ),
        headers: {'Last-Event-ID': ?lastEventId?.toString()},
      ).expand((event) => [?_parseLogEvent(event.data)]);

  Map<String, String> get _headers => {'Authorization': 'Bearer $token'};

  Stream<ServerSentEvent> _serverSentEvents(
    Uri url, {
    Map<String, String> headers = const {},
  }) async* {
    final request = http.Request('GET', url)
      ..headers.addAll({..._headers, ...headers, 'Accept': 'text/event-stream'});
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
      yield* lines.transform(serverSentEvents());
    } finally {
      _log.info('Disconnected from $url');
    }
  }

  Map<String, Object?> _decode(String data) => jsonDecode(data) as Map<String, Object?>;

  // Keeps a malformed payload recognisable without flooding the log
  String _preview(String data) => data.length <= 200 ? data : '${data.substring(0, 200)}…';

  LogEvent? _parseLogEvent(String data) {
    try {
      return logEventFromJson(_decode(data));
    } catch (error, stackTrace) {
      _log.warning('Skipping malformed event log entry: ${_preview(data)}', error, stackTrace);
      return null;
    }
  }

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
  const DevicesSnapshot(this.devices, this.integrations);

  final List<Device> devices;
  final List<Integration> integrations;
}

final class DevicePropertyChanged extends DeviceEvent {
  const DevicePropertyChanged({required this.deviceId, required this.property, this.lastSeen});

  final String deviceId;
  final Property property;
  final DateTime? lastSeen;
}

final class DeviceClaimChanged extends DeviceEvent {
  const DeviceClaimChanged({required this.deviceId, this.claim});

  final String deviceId;

  /// Null when the claim is released.
  final Claim? claim;
}

/// The device was reached without changing any of its properties.
final class DeviceSeen extends DeviceEvent {
  const DeviceSeen({required this.deviceId, required this.lastSeen});

  final String deviceId;
  final DateTime lastSeen;
}

class HearthClientException implements Exception {
  const HearthClientException(this.statusCode, this.reasonPhrase, this.body);

  final int statusCode;
  final String? reasonPhrase;
  final String body;

  @override
  String toString() => 'HearthClientException($statusCode $reasonPhrase): $body';
}
