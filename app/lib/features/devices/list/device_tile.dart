import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/features/devices/connectivity_dot.dart';
import 'package:hearth_app/features/devices/list/device_row.dart';
import 'package:hearth_app/features/devices/list/device_row_model.dart';
import 'package:hearth_app/features/devices/list/light_color.dart';
import 'package:hearth_app/features/devices/status_line.dart';
import 'package:material_ui/material_ui.dart';

class DeviceTile extends StatelessWidget {
  const DeviceTile(this.device, {required this.now, this.onTap, super.key});

  final Device device;
  final DateTime now;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final model = summarize(device, now: now);
    final tint = model.tint;

    return DeviceRow(
      icon: model.icon,
      color: tint == null ? theme.colorScheme.primary : legible(tint, theme.brightness),
      lit: model.lit,
      name: model.name,
      subtitle: StatusLine(model.status, status: ConnectivityDot(model.connectivity)),
      trailing: switch (model.trailing) {
        NoTrailing() => const SizedBox.shrink(),
      },
      onTap: onTap,
    );
  }
}
