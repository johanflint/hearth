import 'dart:async';

import 'package:collection/collection.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:hearth_app/core/device_repository.dart';
import 'package:hearth_app/core/group_repository.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/group.dart';
import 'package:hearth_app/domain/integration.dart';
import 'package:hearth_app/domain/property_key.dart';

class DevicesBloc extends Bloc<DevicesEvent, DevicesState> {
  DevicesBloc(
    this._deviceRepository,
    this._groupRepository, {
    this.retryDelay = const Duration(seconds: 3),
  }) : super(const DevicesState()) {
    on<DevicesStarted>(_onStarted);
  }

  final DeviceRepository _deviceRepository;
  final GroupRepository _groupRepository;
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

  Future<void> _onStarted(DevicesStarted event, Emitter<DevicesState> emit) async {
    while (!emit.isDone) {
      try {
        // Groups have no events; refetching on every connect picks up changes
        var groups = state.groups;
        try {
          groups = await _groupRepository.groups();
        } on Exception catch (error, stackTrace) {
          addError(error, stackTrace);
        }
        if (emit.isDone) {
          return;
        }

        await emit.forEach(
          _deviceRepository.watch(),
          onData: (snapshot) => DevicesState(
            status: .live,
            devices: snapshot.devices,
            groups: groups,
            integrations: snapshot.integrations,
          ),
        );
      } on Exception catch (error, stackTrace) {
        addError(error, stackTrace);
      }

      if (emit.isDone) {
        return;
      }

      // Keep showing the last known devices; the server sends a fresh snapshot on reconnect
      emit(
        DevicesState(
          status: .reconnecting,
          devices: state.devices,
          groups: state.groups,
          integrations: state.integrations,
        ),
      );
      await Future.any([Future<void>.delayed(retryDelay), _closing.future]);
      // Closing wakes the delay before the emitter is done
      if (_closing.isCompleted) {
        return;
      }
    }
  }
}

sealed class DevicesEvent {
  const DevicesEvent();
}

final class DevicesStarted extends DevicesEvent {
  const DevicesStarted();
}

enum ConnectionStatus { connecting, live, reconnecting }

@immutable
class DevicesState {
  const DevicesState({
    this.status = .connecting,
    this.devices = const {},
    this.integrations = const {},
    this.groups = const [],
  });

  final ConnectionStatus status;
  final Map<String, Device> devices;

  /// By id.
  final Map<String, Integration> integrations;
  final List<Group> groups;

  int get disconnectedCount => devices.values.where((device) => device.isUnreachable).length;

  Group? deviceGroup(String deviceId) =>
      groups.firstWhereOrNull((group) => group.deviceIds.contains(deviceId));

  Integration? deviceIntegration(String deviceId) => integrations[devices[deviceId]?.integrationId];
}
