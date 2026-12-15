import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/property_key.dart';
import 'package:hearth_app/features/devices/date_time_extension.dart';
import 'package:hearth_app/features/devices/detail/details_card.dart';
import 'package:hearth_app/features/devices/detail/light_state.dart';
import 'package:hearth_app/features/devices/detail/status_card.dart';
import 'package:hearth_app/features/devices/detail/value_row.dart';
import 'package:hearth_app/features/devices/light_color.dart';
import 'package:hearth_app/features/devices/property_extension.dart';
import 'package:hearth_app/theme/dimensions.dart';
import 'package:hearth_app/widgets/clock.dart';
import 'package:material_ui/material_ui.dart';

class LightOverview extends StatelessWidget {
  const LightOverview({super.key, required this.device});

  final Device device;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final light = LightState.of(device);
    final reachable = !device.isUnreachable;
    final lit = light.isOn && reachable;
    final details = lit ? _details(light) : <Widget>[];

    return Column(
      crossAxisAlignment: .stretch,
      spacing: Spacing.md,
      children: [
        Clock(
          builder: (_, now) => StatusCard(
            icon: Icons.lightbulb_outline,
            color: switch (light.color) {
              final color? => legible(color, theme.brightness),
              null => theme.colorScheme.primary,
            },
            lit: lit,
            title: switch ((reachable, light.isOn)) {
              (false, _) => 'Unknown',
              (_, true) => 'On',
              _ => 'Off',
            },
            subtitle: switch ((reachable, light.lastChanged)) {
              (true, final at?) => 'Turned ${light.isOn ? 'on' : 'off'} ${at.timeAgo(now)}',
              _ => null,
            },
          ),
        ),
        if (details.isNotEmpty) DetailsCard(rows: details),
      ],
    );
  }
}

List<Widget> _details(LightState light) => [
  if (light.brightness?.format(atLeast: 1) case final brightness?)
    ValueRow(label: 'Brightness', value: brightness),
  if (light.color case final color?)
    ValueRow(label: 'Color', value: colorName(color) ?? 'Custom', leading: _Swatch(color))
  else if (light.colorTemperature?.format() case final colorTemperature?)
    ValueRow(label: 'Color temperature', value: colorTemperature),
];

// Not optically centred on the text (~2 px high); accepted, as colour controls replace this row.
class _Swatch extends StatelessWidget {
  const _Swatch(this.color);

  final Color color;

  @override
  Widget build(BuildContext context) => DecoratedBox(
    decoration: BoxDecoration(
      color: color,
      shape: BoxShape.circle,
      border: Border.all(color: Theme.of(context).colorScheme.outlineVariant),
    ),
    child: const SizedBox.square(dimension: 14),
  );
}
