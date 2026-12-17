import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/property_key.dart';
import 'package:hearth_app/features/devices/date_time_extension.dart';
import 'package:hearth_app/features/devices/detail/details_card.dart';
import 'package:hearth_app/features/devices/detail/status_card.dart';
import 'package:hearth_app/features/devices/detail/value_row.dart';
import 'package:hearth_app/features/devices/presence_sensor_state.dart';
import 'package:hearth_app/theme/dimensions.dart';
import 'package:hearth_app/widgets/clock.dart';
import 'package:material_ui/material_ui.dart';

class PresenceSensorOverview extends StatelessWidget {
  const PresenceSensorOverview({super.key, required this.device});

  final Device device;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final presenceSensor = PresenceSensorState.of(device);
    final details = device.isReachable ? _details(presenceSensor) : <Widget>[];

    return Column(
      crossAxisAlignment: .stretch,
      spacing: Spacing.md,
      children: [
        Clock(
          builder: (_, now) => StatusCard(
            icon: Icons.sensor_occupied_outlined,
            color: theme.colorScheme.primary,
            lit: device.isReachable && presenceSensor.occupiedCount > 0,
            title: switch ((device.isReachable, presenceSensor.occupiedCount)) {
              (false, _) => 'Unknown',
              (_, 0) => 'No presence',
              // The details card shows which zones
              (_, _) => 'Presence',
            },
            subtitle: switch ((device.isReachable, presenceSensor.lastChanged)) {
              (true, PresenceZone(:final number, :final isOccupied, lastChanged: final at?)) =>
                switch ((presenceSensor.zones.length == 1, isOccupied)) {
                  (true, true) => 'Detected ${at.timeAgo(now)}',
                  (true, false) => 'Last presence ${at.timeAgo(now)}',
                  (false, true) => 'Zone $number detected ${at.timeAgo(now)}',
                  (false, false) => 'Zone $number cleared ${at.timeAgo(now)}',
                },
              _ => null,
            },
          ),
        ),
        if (details.isNotEmpty) DetailsCard(rows: details),
      ],
    );
  }
}

// A single zone is already summed up by the status card
List<Widget> _details(PresenceSensorState presenceSensor) => [
  if (presenceSensor.zones.length > 1)
    for (final zone in presenceSensor.zones)
      ValueRow(label: 'Zone ${zone.number}', value: zone.isOccupied ? 'Presence' : 'No presence'),
];
