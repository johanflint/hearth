import 'package:hearth_app/core/hearth_client.dart';
import 'package:hearth_app/domain/device.dart';

class DeviceRepository {
  const DeviceRepository(this._client);

  final HearthClient _client;

  /// All devices by id, emitted after every change.
  /// Unchanged devices keep their instance. Ends with an error when the connection drops, the
  /// next call starts over with a fresh snapshot.
  Stream<Map<String, Device>> watch() async* {
    var devices = const <String, Device>{};
    await for (final event in _client.deviceEvents()) {
      final updated = applyEvent(devices, event);
      if (identical(updated, devices)) {
        continue;
      }

      devices = updated;
      yield devices;
    }
  }

  Map<String, Device> applyEvent(Map<String, Device> devices, DeviceEvent event) => switch (event) {
    DevicesSnapshot(:final devices) => {for (final device in devices) device.id: device},
    DevicePropertyChanged(:final deviceId, :final property) => switch (devices[deviceId]) {
      final device? => {...devices, deviceId: device.withProperty(property)},
      null => devices,
    },
  };
}
