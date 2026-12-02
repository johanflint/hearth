import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/features/devices/device_row_model.dart';
import 'package:hearth_app/features/devices/device_tile.dart';
import 'package:hearth_app/features/devices/devices_bloc.dart';
import 'package:hearth_app/theme/dimensions.dart';
import 'package:hearth_app/theme/hearth_colors.dart';
import 'package:hearth_app/widgets/clock.dart';
import 'package:hearth_app/widgets/section.dart';
import 'package:material_ui/material_ui.dart';

class DevicesPage extends StatelessWidget {
  const DevicesPage({super.key});

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      body: SafeArea(
        child: SingleChildScrollView(
          padding: Spacing.page,
          child: Center(
            child: ConstrainedBox(
              constraints: const BoxConstraints(maxWidth: Layout.contentMaxWidth),
              child: const Column(
                crossAxisAlignment: .stretch,
                spacing: Spacing.xl,
                children: [_Header(), _DeviceList()],
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _Header extends StatelessWidget {
  const _Header();

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = theme.extension<HearthColors>()!;

    return Column(
      crossAxisAlignment: .start,
      spacing: Spacing.xs,
      children: [
        Semantics(header: true, child: Text('Devices', style: theme.textTheme.headlineLarge)),
        BlocSelector<DevicesBloc, DevicesState, (ConnectionStatus, int, int)>(
          selector: (state) => (state.status, state.devices.length, state.disconnectedCount),
          builder: (context, selected) {
            final (status, deviceCount, disconnectedCount) = selected;
            final scheme = theme.colorScheme;

            final devices = deviceCount == 1 ? '1 device' : '$deviceCount devices';
            final spans = switch (status) {
              .connecting => [const TextSpan(text: 'Connecting…')],
              .live => [
                TextSpan(text: devices),
                if (disconnectedCount > 0) ...[
                  const TextSpan(text: ' · '),
                  TextSpan(
                    text: '$disconnectedCount unreachable',
                    style: TextStyle(color: scheme.error),
                  ),
                ],
              ],
              .reconnecting => [
                TextSpan(text: devices),
                const TextSpan(text: ' · '),
                TextSpan(
                  text: 'reconnecting…',
                  style: TextStyle(color: colors.warning),
                ),
              ],
            };

            return Text.rich(
              TextSpan(children: spans),
              style: theme.textTheme.bodyLarge?.copyWith(color: scheme.onSurfaceVariant),
            );
          },
        ),
      ],
    );
  }
}

class _DeviceList extends StatelessWidget {
  const _DeviceList();

  @override
  Widget build(BuildContext context) {
    return Section(
      title: 'Devices',
      child: Card(
        margin: EdgeInsets.zero,
        clipBehavior: Clip.antiAlias,
        child: BlocSelector<DevicesBloc, DevicesState, (ConnectionStatus, List<Device>)>(
          selector: (state) => (state.status, state.devices.values.toList()),
          builder: (context, selected) {
            final (status, devices) = selected;
            final filteredDevices = devices.values
                .where((device) => supportedDeviceTypes.contains(device.type))
                .toList();

            return Clock(
              builder: (context, now) => Column(
                children: [
                  for (final (index, device) in filteredDevices.indexed) ...[
                    if (index > 0)
                      const Divider(height: 1, indent: Spacing.lg, endIndent: Spacing.lg),
                    DeviceTile(device, now: now, key: Key(device.id)),
                  ],
                ],
              ),
            );
          },
        ),
      ),
    );
  }
}
