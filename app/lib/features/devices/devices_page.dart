import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/group.dart';
import 'package:hearth_app/features/devices/device_filter.dart';
import 'package:hearth_app/features/devices/device_filter_bar.dart';
import 'package:hearth_app/features/devices/device_filter_cubit.dart';
import 'package:hearth_app/features/devices/device_section.dart';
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
    return BlocProvider(
      create: (_) => DeviceFilterCubit(.all),
      child: Scaffold(
        body: SafeArea(
          child: SingleChildScrollView(
            padding: Spacing.page,
            child: Center(
              child: ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: Layout.contentMaxWidth),
                child: const Column(
                  crossAxisAlignment: .stretch,
                  spacing: Spacing.xl,
                  children: [_Header(), _Filters(), _DeviceSections()],
                ),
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

class _Filters extends StatelessWidget {
  const _Filters();

  @override
  Widget build(BuildContext context) {
    final devices = context.select((DevicesBloc bloc) => bloc.state.devices);
    final counts = countsFor(devices.values);
    final selected = effectiveFilter(context.watch<DeviceFilterCubit>().state, counts);

    return DeviceFilterBar(
      counts: counts,
      selected: selected,
      onSelected: context.read<DeviceFilterCubit>().select,
    );
  }
}

class _DeviceSections extends StatelessWidget {
  const _DeviceSections();

  @override
  Widget build(BuildContext context) {
    final deviceFilter = context.watch<DeviceFilterCubit>().state;

    return BlocSelector<
      DevicesBloc,
      DevicesState,
      (ConnectionStatus, Map<String, Device>, List<Group>)
    >(
      selector: (state) => (state.status, state.devices, state.groups),
      builder: (context, selected) {
        final (status, devices, groups) = selected;
        final filter = effectiveFilter(deviceFilter, countsFor(devices.values));

        return Clock(
          builder: (context, now) => Column(
            crossAxisAlignment: .stretch,
            spacing: Spacing.xl,
            children: [
              for (final section in sectionsFor(visibleDevices(devices, filter), groups))
                Section(
                  title: section.title,
                  child: _DeviceCard(section.devices, now: now),
                ),
            ],
          ),
        );
      },
    );
  }
}

class _DeviceCard extends StatelessWidget {
  const _DeviceCard(this.devices, {required this.now});

  final List<Device> devices;
  final DateTime now;

  @override
  Widget build(BuildContext context) => Card(
    margin: EdgeInsets.zero,
    clipBehavior: Clip.antiAlias,
    child: Column(
      children: [
        for (final (index, device) in devices.indexed) ...[
          if (index > 0) const Divider(height: 1, indent: Spacing.lg, endIndent: Spacing.lg),
          DeviceTile(device, now: now, key: Key(device.id)),
        ],
      ],
    ),
  );
}
