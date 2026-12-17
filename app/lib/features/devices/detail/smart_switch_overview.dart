import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/property_key.dart';
import 'package:hearth_app/features/devices/date_time_extension.dart';
import 'package:hearth_app/features/devices/detail/details_card.dart';
import 'package:hearth_app/features/devices/detail/smart_switch_state.dart';
import 'package:hearth_app/features/devices/detail/status_card.dart';
import 'package:hearth_app/features/devices/detail/value_row.dart';
import 'package:hearth_app/theme/dimensions.dart';
import 'package:hearth_app/widgets/clock.dart';
import 'package:material_ui/material_ui.dart';

class SmartSwitchOverview extends StatelessWidget {
  const SmartSwitchOverview({super.key, required this.device});

  final Device device;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final smartSwitch = SmartSwitchState.of(device);
    final reachable = !device.isUnreachable;
    final lit = reachable && smartSwitch.onCount > 0;
    final details = reachable ? _details(smartSwitch) : <Widget>[];

    return Column(
      crossAxisAlignment: .stretch,
      spacing: Spacing.md,
      children: [
        Clock(
          builder: (_, now) => StatusCard(
            icon: lit ? Icons.toggle_on_outlined : Icons.toggle_off_outlined,
            color: theme.colorScheme.primary,
            lit: lit,
            title: switch ((reachable, smartSwitch.onCount)) {
              (false, _) => 'Unknown',
              (_, 0) => 'Off',
              (_, final onCount) when onCount == smartSwitch.channels.length => 'On',
              (_, final onCount) => '$onCount of ${smartSwitch.channels.length} on',
            },
            subtitle: switch ((reachable, smartSwitch.lastChanged)) {
              (true, SwitchChannel(:final number, :final isOn, lastChanged: final at?)) =>
                '${smartSwitch.channels.length == 1 ? 'Turned' : 'Channel $number turned'} '
                    '${isOn ? 'on' : 'off'} ${at.timeAgo(now)}',
              _ => null,
            },
          ),
        ),
        if (details.isNotEmpty) DetailsCard(rows: details),
      ],
    );
  }
}

// A single channel is already summed up by the status card
List<Widget> _details(SmartSwitchState smartSwitch) => [
  if (smartSwitch.channels.length > 1)
    for (final channel in smartSwitch.channels)
      ValueRow(label: 'Channel ${channel.number}', value: channel.isOn ? 'On' : 'Off'),
];
