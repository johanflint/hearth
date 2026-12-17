import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:go_router/go_router.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/group.dart';
import 'package:hearth_app/domain/property_key.dart';
import 'package:hearth_app/features/devices/connectivity_dot.dart';
import 'package:hearth_app/features/devices/detail/contact_sensor_overview.dart';
import 'package:hearth_app/features/devices/detail/light_overview.dart';
import 'package:hearth_app/features/devices/detail/motion_sensor_overview.dart';
import 'package:hearth_app/features/devices/detail/presence_sensor_overview.dart';
import 'package:hearth_app/features/devices/detail/remote_overview.dart';
import 'package:hearth_app/features/devices/detail/smart_switch_overview.dart';
import 'package:hearth_app/features/devices/devices_bloc.dart';
import 'package:hearth_app/features/devices/empty_state.dart';
import 'package:hearth_app/features/devices/status_line.dart';
import 'package:hearth_app/theme/dimensions.dart';
import 'package:material_ui/material_ui.dart';

class DeviceDetailPage extends StatelessWidget {
  const DeviceDetailPage({required this.deviceId, super.key});

  final String deviceId;

  @override
  Widget build(BuildContext context) {
    return BlocSelector<DevicesBloc, DevicesState, (ConnectionStatus, Device?, Group?)>(
      selector: (state) => (state.status, state.devices[deviceId], state.deviceGroup(deviceId)),
      builder: (context, selected) {
        final (status, device, group) = selected;

        return Scaffold(
          appBar: AppBar(
            automaticallyImplyLeading: false,
            // the default 56 is too narrow for the label
            leadingWidth: MediaQuery.textScalerOf(context).scale(112),
            leading: Align(
              alignment: .centerLeft,
              child: TextButton.icon(
                onPressed: () => context.canPop() ? context.pop() : context.go('/devices'),
                icon: const Icon(Icons.chevron_left),
                label: const Text('Devices'),
              ),
            ),
          ),
          body: SafeArea(
            child: switch (device) {
              null when status == .live => const _NotFound(),
              null => const _Loading(),
              final device => SingleChildScrollView(
                padding: Spacing.page,
                child: Column(
                  crossAxisAlignment: .stretch,
                  spacing: Spacing.xl,
                  children: [
                    _Header(device: device, group: group),
                    if (device.type == .light) LightOverview(device: device),
                    if (device.type == .motionSensor) MotionSensorOverview(device: device),
                    if (device.type == .contactSensor) ContactSensorOverview(device: device),
                    if (device.type == .remote) RemoteOverview(device: device),
                    if (device.type == .smartSwitch) SmartSwitchOverview(device: device),
                    if (device.type == .presenceSensor) PresenceSensorOverview(device: device),
                  ],
                ),
              ),
            },
          ),
        );
      },
    );
  }
}

class _Header extends StatelessWidget {
  const _Header({required this.device, this.group});

  final Device device;
  final Group? group;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final scheme = theme.colorScheme;

    return Column(
      crossAxisAlignment: .start,
      spacing: Spacing.xs,
      children: [
        Semantics(header: true, child: Text(device.name, style: theme.textTheme.headlineLarge)),
        Row(
          spacing: Spacing.md,
          children: [
            if (group case final group?)
              Flexible(
                child: Text(
                  group.name,
                  maxLines: 1,
                  overflow: .ellipsis,
                  style: theme.textTheme.bodyLarge?.copyWith(color: scheme.onSurfaceVariant),
                ),
              ),
            StatusLine(
              device.connectivity.label,
              status: ConnectivityDot(device.connectivity),
              style: theme.textTheme.bodyLarge,
            ),
          ],
        ),
      ],
    );
  }
}

class _NotFound extends StatelessWidget {
  const _NotFound();

  @override
  Widget build(BuildContext context) => SingleChildScrollView(
    padding: Spacing.page,
    child: EmptyState(
      icon: Icons.search_off,
      title: 'Device not found',
      message: 'It may have been removed, or the link is wrong.',
      action: TextButton(
        onPressed: () => context.go('/devices'),
        child: const Text('Back to devices'),
      ),
    ),
  );
}

class _Loading extends StatelessWidget {
  const _Loading();

  @override
  Widget build(BuildContext context) => const Center(child: CircularProgressIndicator());
}
