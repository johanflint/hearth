import 'dart:async';

import 'package:hearth_app/core/hearth_client.dart';
import 'package:hearth_app/domain/device.dart';

class DeviceRepository {
  const DeviceRepository(this._client);

  final HearthClient _client;

  /// All devices by id, emitted after every change.
  /// Unchanged devices keep their instance. Ends with an error when the connection drops, the
  /// next call starts over with a fresh snapshot.
  Stream<Map<String, Device>> watch() {
    var devices = const <String, Device>{};

    // Transforming instead of looping with await for, so a cancel reaches the connection at once
    return _client.deviceEvents().transform(
      StreamTransformer.fromHandlers(
        handleData: (event, sink) {
          final updated = applyEvent(devices, event);
          if (!identical(updated, devices)) {
            devices = updated;
            sink.add(devices);
          }
        },
      ),
    );
  }

  Map<String, Device> applyEvent(Map<String, Device> devices, DeviceEvent event) => switch (event) {
    DevicesSnapshot(:final devices) => {for (final device in devices) device.id: device},
    DevicePropertyChanged(:final deviceId, :final property) => switch (devices[deviceId]) {
      final device? => {...devices, deviceId: device.withProperty(property)},
      null => devices,
    },
    DeviceClaimChanged(:final deviceId, :final claim) => switch (devices[deviceId]) {
      final device? => {...devices, deviceId: device.withClaim(claim)},
      null => devices,
    },
  };
}
