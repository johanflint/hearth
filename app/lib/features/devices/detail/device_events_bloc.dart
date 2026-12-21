import 'dart:async';

import 'package:flutter/widgets.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:hearth_app/core/event_log_repository.dart';
import 'package:hearth_app/domain/log_event.dart';

/// A device's event log, newest first: the latest page, live events on top and older pages below.
class DeviceEventsBloc extends Bloc<DeviceEventsEvent, DeviceEventsState> {
  DeviceEventsBloc(
    this._repository, {
    required this.deviceId,
    this.retryDelay = const Duration(seconds: 3),
  }) : super(const DeviceEventsState()) {
    on<DeviceEventsStarted>(_onStarted);
    on<OlderDeviceEventsRequested>(_onOlderRequested);
  }

  final EventLogRepository _repository;
  final String deviceId;
  final Duration retryDelay;
  final _closing = Completer<void>();

  @override
  Future<void> close() {
    // Wakes a pending retry delay, closing waits for the event handler to finish
    if (!_closing.isCompleted) {
      _closing.complete();
    }
    return super.close();
  }

  // Loads the latest page, then follows the log until the bloc closes. Retrying after a failure
  // starts over, otherwise it starts only once.
  Future<void> _onStarted(DeviceEventsStarted event, Emitter<DeviceEventsState> emit) async {
    if (state.status != .initial && state.status != .failed) {
      return;
    }

    emit(state.copyWith(status: .loading));
    try {
      final page = await _repository.deviceEvents(deviceId);
      emit(DeviceEventsState(status: .loaded, events: page.events, nextBefore: page.nextBefore));
    } on Exception catch (error, stackTrace) {
      addError(error, stackTrace);
      emit(state.copyWith(status: .failed));
      return;
    }

    while (!emit.isDone) {
      try {
        // Continues after the newest event shown, so nothing logged in between is missed. Without
        // events that's every event of the device.
        await emit.forEach(
          _repository.watchDeviceEvents(deviceId, after: state.events.firstOrNull?.id ?? 0),
          onData: (event) => state.copyWith(events: [event, ...state.events]),
        );
      } on Exception catch (error, stackTrace) {
        addError(error, stackTrace);
      }

      if (emit.isDone) {
        return;
      }

      await Future.any([Future<void>.delayed(retryDelay), _closing.future]);
      // Closing wakes the delay before the emitter is done
      if (_closing.isCompleted) {
        return;
      }
    }
  }

  // Retrying after a failure repeats the same request
  Future<void> _onOlderRequested(
    OlderDeviceEventsRequested event,
    Emitter<DeviceEventsState> emit,
  ) async {
    if (state.nextBefore == null || state.olderStatus == .loading) {
      return;
    }
    emit(state.copyWith(olderStatus: .loading));

    try {
      final page = await _repository.deviceEvents(deviceId, before: state.nextBefore);
      // Reads the state again, live events may have arrived in the meantime
      emit(
        DeviceEventsState(
          status: state.status,
          events: [...state.events, ...page.events],
          nextBefore: page.nextBefore,
        ),
      );
    } on Exception catch (error, stackTrace) {
      addError(error, stackTrace);
      emit(state.copyWith(olderStatus: .failed));
    }
  }
}

sealed class DeviceEventsEvent {
  const DeviceEventsEvent();
}

final class DeviceEventsStarted extends DeviceEventsEvent {
  const DeviceEventsStarted();
}

final class OlderDeviceEventsRequested extends DeviceEventsEvent {
  const OlderDeviceEventsRequested();
}

enum DeviceEventsStatus { initial, loading, loaded, failed }

@immutable
class DeviceEventsState {
  const DeviceEventsState({
    this.status = .initial,
    this.olderStatus = .loaded,
    this.events = const [],
    this.nextBefore,
  });

  /// Of the latest page.
  final DeviceEventsStatus status;

  /// Of the page before [nextBefore], loaded until one is requested.
  final DeviceEventsStatus olderStatus;

  final List<LogEvent> events;
  final int? nextBefore;

  DeviceEventsState copyWith({
    DeviceEventsStatus? status,
    DeviceEventsStatus? olderStatus,
    List<LogEvent>? events,
  }) => DeviceEventsState(
    status: status ?? this.status,
    olderStatus: olderStatus ?? this.olderStatus,
    events: events ?? this.events,
    nextBefore: nextBefore,
  );
}
