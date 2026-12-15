import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/property_key.dart';
import 'package:hearth_app/features/devices/list/device_row.dart';
import 'package:hearth_app/features/devices/list/device_row_model.dart';
import 'package:hearth_app/features/devices/list/light_color.dart';
import 'package:hearth_app/features/devices/list/status_line.dart';
import 'package:hearth_app/theme/hearth_colors.dart';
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
      subtitle: StatusLine(model.status, status: _ConnectivityDot(model.connectivity)),
      trailing: switch (model.trailing) {
        NoTrailing() => const SizedBox.shrink(),
      },
      onTap: onTap,
    );
  }
}

class _ConnectivityDot extends StatelessWidget {
  const _ConnectivityDot(this.connectivity);

  final Connectivity connectivity;

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).extension<HearthColors>()!;
    final scheme = Theme.of(context).colorScheme;

    final color = switch (connectivity) {
      Connectivity.connected => colors.success,
      Connectivity.issues => colors.warning,
      Connectivity.disconnected => scheme.error,
      Connectivity.unknown => scheme.outline,
    };
    final filled = connectivity != .unknown;

    return DecoratedBox(
      decoration: BoxDecoration(
        shape: BoxShape.circle,
        color: filled ? color : null,
        border: filled ? null : Border.all(color: color, width: 1.5),
      ),
      child: const SizedBox.square(dimension: 6),
    );
  }
}
