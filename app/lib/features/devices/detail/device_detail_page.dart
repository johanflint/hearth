import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:go_router/go_router.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/group.dart';
import 'package:hearth_app/domain/integration.dart';
import 'package:hearth_app/domain/property_key.dart';
import 'package:hearth_app/features/devices/connectivity_dot.dart';
import 'package:hearth_app/features/devices/detail/claim_card.dart';
import 'package:hearth_app/features/devices/detail/claim_release_cubit.dart';
import 'package:hearth_app/features/devices/detail/contact_sensor_overview.dart';
import 'package:hearth_app/features/devices/detail/events_tab.dart';
import 'package:hearth_app/features/devices/detail/integration_tab.dart';
import 'package:hearth_app/features/devices/detail/light_overview.dart';
import 'package:hearth_app/features/devices/detail/motion_sensor_overview.dart';
import 'package:hearth_app/features/devices/detail/presence_sensor_overview.dart';
import 'package:hearth_app/features/devices/detail/properties_tab.dart';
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
    return BlocSelector<
      DevicesBloc,
      DevicesState,
      (ConnectionStatus, Device?, Group?, Integration?)
    >(
      selector: (state) => (
        state.status,
        state.devices[deviceId],
        state.deviceGroup(deviceId),
        state.deviceIntegration(deviceId),
      ),
      builder: (context, selected) {
        final (status, device, group, integration) = selected;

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
              final device => DefaultTabController(
                length: 4,
                child: Column(
                  crossAxisAlignment: .stretch,
                  children: [
                    Padding(
                      padding: const EdgeInsets.fromLTRB(
                        Spacing.xl,
                        Spacing.sm,
                        Spacing.xl,
                        Spacing.md,
                      ),
                      child: _Header(device: device, group: group),
                    ),
                    const TabBar(
                      isScrollable: true,
                      tabAlignment: .start,
                      // Each tab pads its label by 16, so this lines the labels up with the page
                      padding: EdgeInsets.symmetric(horizontal: Spacing.xl - 16),
                      tabs: [
                        Tab(text: 'Overview'),
                        Tab(text: 'Properties'),
                        Tab(text: 'Events'),
                        Tab(text: 'Integration'),
                      ],
                    ),
                    Expanded(
                      child: TabBarView(
                        children: [
                          _TabContent(child: _Overview(device: device)),
                          _TabContent(child: PropertiesTab(device: device)),
                          _TabContent(child: EventsTab(device: device)),
                          _TabContent(
                            child: IntegrationTab(device: device, integration: integration),
                          ),
                        ],
                      ),
                    ),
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

class _TabContent extends StatelessWidget {
  const _TabContent({required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) => SingleChildScrollView(
    padding: const EdgeInsets.fromLTRB(Spacing.xl, Spacing.lg, Spacing.xl, Spacing.xxl),
    child: child,
  );
}

class _Overview extends StatelessWidget {
  const _Overview({required this.device});

  final Device device;

  @override
  Widget build(BuildContext context) => Column(
    crossAxisAlignment: .stretch,
    children: [
      if (device.claim case final claim?)
        BlocProvider(
          // A new claim gets a fresh cubit, so an earlier `released` doesn't hide it
          key: ValueKey(claim.claimedAt),
          create: (context) => ClaimReleaseCubit(context.read(), deviceId: device.id),
          child: ClaimCard(claim: claim),
        ),
      _typeOverview(),
    ],
  );

  Widget _typeOverview() => switch (device.type) {
    .light => LightOverview(device: device),
    .motionSensor => MotionSensorOverview(device: device),
    .remote => RemoteOverview(device: device),
    .contactSensor => ContactSensorOverview(device: device),
    .smartSwitch => SmartSwitchOverview(device: device),
    .presenceSensor => PresenceSensorOverview(device: device),
    .unknown => const EmptyState(
      icon: Icons.devices_other_outlined,
      title: 'No overview',
      message: "Hearth doesn't know this kind of device yet.",
    ),
  };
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
