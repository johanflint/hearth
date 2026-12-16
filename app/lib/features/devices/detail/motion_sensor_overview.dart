import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/property_key.dart';
import 'package:hearth_app/features/devices/date_time_extension.dart';
import 'package:hearth_app/features/devices/detail/details_card.dart';
import 'package:hearth_app/features/devices/detail/motion_sensor_state.dart';
import 'package:hearth_app/features/devices/detail/status_card.dart';
import 'package:hearth_app/features/devices/detail/value_row.dart';
import 'package:hearth_app/features/devices/property_extension.dart';
import 'package:hearth_app/theme/dimensions.dart';
import 'package:hearth_app/widgets/clock.dart';
import 'package:material_ui/material_ui.dart';

class MotionSensorOverview extends StatelessWidget {
  const MotionSensorOverview({super.key, required this.device});

  final Device device;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final motionSensor = MotionSensorState.of(device);
    final reachable = !device.isUnreachable;
    final details = reachable ? _details(motionSensor) : <Widget>[];

    return Column(
      crossAxisAlignment: .stretch,
      spacing: Spacing.md,
      children: [
        Clock(
          builder: (_, now) => StatusCard(
            icon: reachable && motionSensor.motion == true
                ? Icons.directions_run_outlined
                : Icons.directions_walk_outlined,
            color: theme.colorScheme.primary,
            lit: false,
            title: switch ((reachable, motionSensor.motion)) {
              (false, _) => 'Unknown',
              (_, true) => 'Motion',
              (_, false) => 'No motion',
              (_, null) => 'No reading',
            },
            subtitle: switch ((reachable, motionSensor.motion, motionSensor.lastChanged)) {
              (true, true, final at?) => 'Detected ${at.timeAgo(now)}',
              (true, false, final at?) => 'Last motion ${at.timeAgo(now)}',
              _ => null,
            },
          ),
        ),
        if (details.isNotEmpty) DetailsCard(rows: details),
      ],
    );
  }
}

List<Widget> _details(MotionSensorState motionSensor) => [
  if (motionSensor.temperature?.format() case final temperature?)
    ValueRow(label: 'Temperature', value: temperature),
  if (motionSensor.illuminance?.format() case final illuminance?)
    ValueRow(label: 'Light level', value: illuminance),
  if (motionSensor.batteryLevel?.format() case final batteryLevel?)
    ValueRow(label: 'Battery', value: batteryLevel),
];
