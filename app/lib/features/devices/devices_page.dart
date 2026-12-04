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
      child: BlocSelector<DevicesBloc, DevicesState, bool>(
        selector: (state) => state.devices.isNotEmpty,
        builder: (context, hasDevices) {
          return Scaffold(
            body: SafeArea(
              child: SingleChildScrollView(
                padding: Spacing.page,
                child: Center(
                  child: ConstrainedBox(
                    constraints: const BoxConstraints(maxWidth: Layout.contentMaxWidth),
                    child: Column(
                      crossAxisAlignment: .stretch,
                      spacing: Spacing.xl,
                      children: [
                        const _Header(),
                        if (hasDevices) const _Filters(),
                        const _DeviceSections(),
                      ],
                    ),
                  ),
                ),
              ),
            ),
          );
        },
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
              .reconnecting when deviceCount > 0 => [
                TextSpan(text: devices),
                const TextSpan(text: ' · '),
                TextSpan(
                  text: 'reconnecting…',
                  style: TextStyle(color: colors.warning),
                ),
              ],
              .connecting || .reconnecting => [const TextSpan(text: 'Connecting…')],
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
        if (devices.isEmpty) {
          return status == .live ? const _NoDevices() : const _Connecting();
        }

        final filter = effectiveFilter(deviceFilter, countsFor(devices.values));

        return Clock(
          builder: (context, now) => Column(
            crossAxisAlignment: .stretch,
            spacing: Spacing.xl,
            children: [
              for (final section in sectionsFor(devices, groups, filter))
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

/// Placeholder rows in the shape of [DeviceRow], shown until the first snapshot arrives.
/// The header already says "Connecting…", so this stays quiet: no spinner, no text.
class _Connecting extends StatelessWidget {
  const _Connecting();

  @override
  Widget build(BuildContext context) => ExcludeSemantics(
    child: Card(
      margin: EdgeInsets.zero,
      child: Column(
        children: [
          for (final (index, width) in const [140.0, 110.0, 160.0].indexed) ...[
            if (index > 0) const Divider(height: 1, indent: Spacing.lg, endIndent: Spacing.lg),
            _PlaceholderRow(nameWidth: width),
          ],
        ],
      ),
    ),
  );
}

class _PlaceholderRow extends StatelessWidget {
  const _PlaceholderRow({required this.nameWidth});

  final double nameWidth;

  @override
  Widget build(BuildContext context) {
    final color = Theme.of(context).colorScheme.surfaceContainerHighest;
    Widget bar(double width, double height) => DecoratedBox(
      decoration: BoxDecoration(color: color, borderRadius: BorderRadius.circular(height / 2)),
      child: SizedBox(width: width, height: height),
    );

    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: Spacing.lg, vertical: Spacing.md),
      child: Row(
        spacing: Spacing.md,
        children: [
          DecoratedBox(
            decoration: BoxDecoration(
              color: color,
              borderRadius: BorderRadius.circular(Radii.control),
            ),
            child: const SizedBox.square(dimension: 44),
          ),
          Column(
            crossAxisAlignment: .start,
            spacing: Spacing.sm,
            children: [bar(nameWidth, 14), bar(72, 10)],
          ),
        ],
      ),
    );
  }
}

/// Connected, but the server knows no devices.
class _NoDevices extends StatelessWidget {
  const _NoDevices();

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final scheme = theme.colorScheme;

    return Card(
      margin: EdgeInsets.zero,
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: Spacing.xl, vertical: Spacing.xxl),
        child: Column(
          spacing: Spacing.sm,
          children: [
            DecoratedBox(
              decoration: BoxDecoration(
                color: scheme.surfaceContainerHighest,
                borderRadius: BorderRadius.circular(Radii.card),
              ),
              child: SizedBox.square(
                dimension: 56,
                child: Icon(Icons.devices_other_outlined, color: scheme.onSurfaceVariant),
              ),
            ),
            const SizedBox(height: Spacing.xs),
            Text('No devices yet', style: theme.textTheme.titleMedium),
            Text(
              'Devices show up here as soon as Hearth discovers them.',
              textAlign: .center,
              style: theme.textTheme.bodyMedium?.copyWith(color: scheme.onSurfaceVariant),
            ),
          ],
        ),
      ),
    );
  }
}
