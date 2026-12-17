import 'package:collection/collection.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/property.dart';

class SmartSwitchState {
  const SmartSwitchState({this.channels = const []});

  factory SmartSwitchState.of(Device device) => SmartSwitchState(
    channels: device.properties.values
        .whereType<BooleanProperty>()
        .where((property) => property.type == .on)
        // Natural order, so switch10 follows switch2
        .sorted((a, b) => compareNatural(a.name, b.name))
        .mapIndexed(
          (index, property) => SwitchChannel(
            number: index + 1,
            isOn: property.value,
            lastChanged: property.changedAt,
          ),
        )
        .toList(),
  );

  final List<SwitchChannel> channels;

  int get onCount => channels.where((channel) => channel.isOn).length;

  /// Null until any channel has changed.
  SwitchChannel? get lastChanged => channels
      .where((channel) => channel.lastChanged != null)
      .sortedBy((channel) => channel.lastChanged!)
      .lastOrNull;
}

class SwitchChannel {
  const SwitchChannel({required this.number, required this.isOn, this.lastChanged});

  /// Counted from 1 in the order of the device's channels, as the device's own ids may start at 0.
  final int number;

  final bool isOn;

  final DateTime? lastChanged;
}
