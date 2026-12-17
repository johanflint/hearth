import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/property_key.dart';
import 'package:hearth_app/features/devices/contact_sensor_state.dart';
import 'package:hearth_app/features/devices/date_time_extension.dart';
import 'package:hearth_app/features/devices/detail/details_card.dart';
import 'package:hearth_app/features/devices/detail/status_card.dart';
import 'package:hearth_app/features/devices/detail/value_row.dart';
import 'package:hearth_app/features/devices/property_extension.dart';
import 'package:hearth_app/theme/dimensions.dart';
import 'package:hearth_app/widgets/clock.dart';
import 'package:material_ui/material_ui.dart';

class ContactSensorOverview extends StatelessWidget {
  const ContactSensorOverview({super.key, required this.device});

  final Device device;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final contactSensor = ContactSensorState.of(device);
    final reachable = device.isReachable;
    final details = reachable ? _details(contactSensor) : <Widget>[];

    return Column(
      crossAxisAlignment: .stretch,
      spacing: Spacing.md,
      children: [
        Clock(
          builder: (_, now) => StatusCard(
            icon: Icons.door_front_door_outlined,
            color: theme.colorScheme.primary,
            lit: reachable && contactSensor.isOpen,
            title: switch ((reachable, contactSensor.contact)) {
              (false, _) => 'Unknown',
              (_, 'open') => 'Open',
              (_, 'closed') => 'Closed',
              _ => 'No reading',
            },
            subtitle: switch ((reachable, contactSensor.contact, contactSensor.lastChanged)) {
              (true, 'open', final at?) => 'Opened ${at.timeAgo(now)}',
              (true, 'closed', final at?) => 'Closed ${at.timeAgo(now)}',
              _ => null,
            },
          ),
        ),
        if (details.isNotEmpty) DetailsCard(rows: details),
      ],
    );
  }
}

List<Widget> _details(ContactSensorState contactSensor) => [
  if (contactSensor.tampered case final tampered?)
    ValueRow(label: 'Tampered', value: tampered ? 'Yes' : 'No'),
  if (contactSensor.batteryLevel?.format() case final batteryLevel?)
    ValueRow(label: 'Battery', value: batteryLevel),
];
