import 'dart:async';

import 'package:hearth_app/core/hearth_client.dart';
import 'package:hearth_app/domain/store_snapshot.dart';

class DeviceRepository {
  const DeviceRepository(this._client);

  final HearthClient _client;

  /// All devices and integrations, emitted after every change.
  /// Unchanged devices keep their instance. Ends with an error when the connection drops, the
  /// next call starts over with a fresh snapshot.
  Stream<StoreSnapshot> watch() {
    var snapshot = const StoreSnapshot();

    // Transforming instead of looping with await for, so a cancel reaches the connection at once
    return _client.deviceEvents().transform(
      StreamTransformer.fromHandlers(
        handleData: (event, sink) {
          final updated = applyEvent(snapshot, event);
          if (!identical(updated, snapshot)) {
            snapshot = updated;
            sink.add(snapshot);
          }
        },
      ),
    );
  }

  StoreSnapshot applyEvent(StoreSnapshot snapshot, DeviceEvent event) => switch (event) {
    DevicesSnapshot(:final devices, :final integrations) => StoreSnapshot(
      devices: {for (final device in devices) device.id: device},
      integrations: {for (final integration in integrations) integration.id: integration},
    ),
    DevicePropertyChanged(:final deviceId, :final property, :final lastSeen) =>
      switch (snapshot.devices[deviceId]) {
        final device? => snapshot.withDevice(device.withProperty(property).withLastSeen(lastSeen)),
        null => snapshot,
      },
    DeviceClaimChanged(:final deviceId, :final claim) => switch (snapshot.devices[deviceId]) {
      final device? => snapshot.withDevice(device.withClaim(claim)),
      null => snapshot,
    },
    DeviceSeen(:final deviceId, :final lastSeen) => switch (snapshot.devices[deviceId]) {
      final device? => snapshot.withDevice(device.withLastSeen(lastSeen)),
      null => snapshot,
    },
  };

  /// The device itself updates through [watch], once the server sends the claimChanged
  Future<void> releaseClaim(String deviceId) => _client.releaseClaim(deviceId);
}
