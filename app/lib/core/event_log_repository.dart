import 'package:hearth_app/core/hearth_client.dart';
import 'package:hearth_app/domain/log_event.dart';

class EventLogRepository {
  const EventLogRepository(this._client);

  final HearthClient _client;

  Future<EventLogPage> deviceEvents(String deviceId, {int? before}) =>
      _client.eventLog(deviceId: deviceId, before: before);

  /// The device's events logged after the one with id [after], as they happen.
  /// Ends with an error when the connection drops.
  Stream<LogEvent> watchDeviceEvents(String deviceId, {required int after}) =>
      _client.eventLogEvents(deviceId: deviceId, lastEventId: after);
}
