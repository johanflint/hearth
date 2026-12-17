import 'package:flutter/foundation.dart';
import 'package:hearth_app/domain/property_value.dart';

/// An entry in the server's event log, newest first.
@immutable
sealed class LogEvent {
  const LogEvent({required this.id, required this.at});

  final int id;
  final DateTime at;
}

final class PropertyChangedEvent extends LogEvent {
  const PropertyChangedEvent({
    required super.id,
    required super.at,
    required this.deviceId,
    required this.propertyName,
    required this.oldValue,
    required this.newValue,
    required this.initiatedBy,
  });

  final String deviceId;
  final String propertyName;

  /// Null when Hearth saw the property for the first time, or when it had no value.
  final PropertyValue? oldValue;

  /// Null when the property has no value, like a sensor that never reported.
  final PropertyValue? newValue;
  final InitiatedBy initiatedBy;
}

final class CommandFailedEvent extends LogEvent {
  const CommandFailedEvent({
    required super.id,
    required super.at,
    required this.deviceId,
    required this.integration,
    required this.reason,
    required this.detail,
  });

  final String deviceId;
  final String integration;
  final FailureReason reason;
  final String detail;
}

final class FlowFailedEvent extends LogEvent {
  const FlowFailedEvent({
    required super.id,
    required super.at,
    required this.flowId,
    required this.detail,
  });

  final String flowId;
  final String detail;
}

enum InitiatedBy { hearth, external, device }

enum FailureReason { timeout, unreachable, rateLimited, rejected, unknown }

/// A page of the event log; [nextBefore] fetches the older page, null when there is none.
@immutable
final class EventLogPage {
  const EventLogPage({required this.events, this.nextBefore});

  final List<LogEvent> events;
  final int? nextBefore;
}
