import 'package:hearth_app/core/property_json.dart';
import 'package:hearth_app/domain/log_event.dart';
import 'package:hearth_app/domain/property_value.dart';
import 'package:logging/logging.dart';

final _log = Logger('hearth.core.log_event_json');

LogEvent? logEventFromJson(Map<String, Object?> json) {
  final id = json['id']! as int;
  final at = DateTime.parse(json['at']! as String);

  return switch (json['type']) {
    'propertyChanged' => PropertyChangedEvent(
      id: id,
      at: at,
      deviceId: json['deviceId']! as String,
      propertyName: json['propertyId']! as String,
      oldValue: _propertyValue(json['oldValue']),
      newValue: _propertyValue(json['newValue']),
      initiatedBy: _initiatedByFromJson(json['initiatedBy']! as Map<String, Object?>),
    ),
    'commandFailed' => CommandFailedEvent(
      id: id,
      at: at,
      deviceId: json['deviceId']! as String,
      integration: json['integration']! as String,
      reason: _reasonFromJson(json['reason']),
      detail: json['detail']! as String,
    ),
    'flowFailed' => FlowFailedEvent(
      id: id,
      at: at,
      flowId: json['flowId']! as String,
      detail: json['detail']! as String,
    ),
    final type => _unknownType(type),
  };
}

PropertyValue? _propertyValue(Object? json) =>
    json == null ? null : propertyValueFromJson(json as Map<String, Object?>);

InitiatedBy _initiatedByFromJson(Map<String, Object?> json) => switch (json['type']) {
  'hearth' => .hearth,
  'external' => .external,
  'device' => .device,
  final type => throw FormatException('Unknown initiatedBy "$type"'),
};

FailureReason _reasonFromJson(Object? wireName) => switch (wireName) {
  'timeout' => .timeout,
  'unreachable' => .unreachable,
  'rateLimited' => .rateLimited,
  'rejected' => .rejected,
  _ => _unknownReason(wireName),
};

FailureReason _unknownReason(Object? wireName) {
  _log.warning('Unknown failure reason "$wireName"');
  return .unknown;
}

LogEvent? _unknownType(Object? type) {
  _log.fine('Ignoring unknown "$type" event');
  return null;
}
