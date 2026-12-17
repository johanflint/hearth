import 'package:collection/collection.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/property.dart';

class PresenceSensorState {
  const PresenceSensorState({this.zones = const []});

  factory PresenceSensorState.of(Device device) => PresenceSensorState(
    zones: device.properties.values
        .whereType<BooleanProperty>()
        .where((property) => property.type == .presence)
        // Natural order, so presenceZone10 follows presenceZone2
        .sorted((a, b) => compareNatural(a.name, b.name))
        .mapIndexed(
          (index, property) => PresenceZone(
            number: index + 1,
            isOccupied: property.value,
            lastChanged: property.changedAt,
          ),
        )
        .toList(),
  );

  final List<PresenceZone> zones;

  int get occupiedCount => zones.where((zone) => zone.isOccupied).length;

  /// Null until any zone has changed.
  PresenceZone? get lastChanged => zones
      .where((zone) => zone.lastChanged != null)
      .sortedBy((zone) => zone.lastChanged!)
      .lastOrNull;
}

class PresenceZone {
  const PresenceZone({required this.number, required this.isOccupied, this.lastChanged});

  /// Counted from 1 in the order of the device's zones, as the device's own ids start at 200.
  final int number;

  final bool isOccupied;

  final DateTime? lastChanged;
}
