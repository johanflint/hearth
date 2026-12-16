import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/property_key.dart';
import 'package:hearth_app/features/devices/date_time_extension.dart';
import 'package:hearth_app/features/devices/detail/details_card.dart';
import 'package:hearth_app/features/devices/detail/remote_state.dart';
import 'package:hearth_app/features/devices/detail/status_card.dart';
import 'package:hearth_app/features/devices/detail/value_row.dart';
import 'package:hearth_app/features/devices/property_extension.dart';
import 'package:hearth_app/theme/dimensions.dart';
import 'package:hearth_app/widgets/clock.dart';
import 'package:material_ui/material_ui.dart';

class RemoteOverview extends StatelessWidget {
  const RemoteOverview({super.key, required this.device});

  final Device device;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final remote = RemoteState.of(device);
    final reachable = !device.isUnreachable;

    // The details show when each button was pressed, so the whole overview follows the clock
    return Clock(
      builder: (_, now) {
        final details = reachable ? _details(remote, now) : <Widget>[];

        return Column(
          crossAxisAlignment: .stretch,
          spacing: Spacing.md,
          children: [
            StatusCard(
              icon: Icons.settings_remote_outlined,
              color: theme.colorScheme.primary,
              lit: false,
              title: switch ((reachable, remote.lastPressed)) {
                (false, _) => 'Unknown',
                (_, _?) => 'Used',
                (_, null) => 'Never used',
              },
              subtitle: switch ((reachable, remote.lastPressed)) {
                (true, RemoteButton(:final number, lastPressed: final at?)) =>
                  'Button $number pressed ${at.timeAgo(now)}',
                _ => null,
              },
            ),
            if (details.isNotEmpty) DetailsCard(rows: details),
          ],
        );
      },
    );
  }
}

List<Widget> _details(RemoteState remote, DateTime now) => [
  for (final button in remote.buttons)
    ValueRow(label: 'Button ${button.number}', value: button.lastPressed?.timeAgo(now) ?? 'Never'),
  if (remote.batteryLevel?.format() case final batteryLevel?)
    ValueRow(label: 'Battery', value: batteryLevel),
];
