import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:go_router/go_router.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/group.dart';
import 'package:hearth_app/features/devices/devices_bloc.dart';
import 'package:hearth_app/features/devices/list/device_filter.dart';
import 'package:hearth_app/features/devices/list/device_filter_bar.dart';
import 'package:hearth_app/features/devices/list/device_filter_cubit.dart';
import 'package:hearth_app/features/devices/list/device_section.dart';
import 'package:hearth_app/features/devices/list/device_tile.dart';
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
      create: (_) => DeviceFilterCubit(const DeviceFilterState()),
      child: BlocListener<DevicesBloc, DevicesState>(
        // The filter has nothing left to show once the last unreachable device returns
        listenWhen: (previous, current) =>
            previous.disconnectedCount > 0 && current.disconnectedCount == 0,
        listener: (context, _) => context.read<DeviceFilterCubit>().clearUnreachable(),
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
                          if (hasDevices)
                            const Column(
                              crossAxisAlignment: .stretch,
                              spacing: Spacing.sm, // + 8px chip tap padding = 16px visible
                              children: [_Search(), _Filters()],
                            ),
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
            // Also while reconnecting, as the filter stays applied to the devices that are shown
            final unreachable = [
              if (disconnectedCount > 0) ...[
                const TextSpan(text: ' '),
                WidgetSpan(
                  alignment: .baseline,
                  baseline: .alphabetic,
                  child: _UnreachableToggle(count: disconnectedCount),
                ),
              ],
            ];
            final spans = switch (status) {
              .live => [TextSpan(text: devices), ...unreachable],
              .reconnecting when deviceCount > 0 => [
                TextSpan(text: devices),
                ...unreachable,
                TextSpan(text: disconnectedCount > 0 ? ' ' : ' · '),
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

class _UnreachableToggle extends StatelessWidget {
  const _UnreachableToggle({required this.count});

  final int count;

  @override
  Widget build(BuildContext context) {
    final active = context.select((DeviceFilterCubit c) => c.state.unreachableOnly);
    final theme = Theme.of(context);
    final color = theme.colorScheme.error;
    final shape = BorderRadius.circular(Radii.control);

    return Semantics(
      button: true,
      selected: active,
      label: '$count unreachable',
      hint: active ? 'Show all devices' : 'Show only unreachable devices',
      excludeSemantics: true,
      child: Material(
        color: color.withValues(alpha: active ? 0.18 : 0.1),
        borderRadius: shape,
        child: InkWell(
          borderRadius: shape,
          onTap: context.read<DeviceFilterCubit>().toggleUnreachable,
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: Spacing.md),
            child: Row(
              mainAxisSize: .min,
              spacing: 2,
              children: [
                Text(
                  '$count unreachable',
                  style: theme.textTheme.bodyLarge?.copyWith(
                    color: color,
                    fontWeight: active ? .w600 : null,
                  ),
                ),
                // The icon is shorter than the cap height, so centring leaves it 1px too high
                Transform.translate(
                  offset: const Offset(0, 1),
                  child: Icon(active ? Icons.close : Icons.chevron_right, size: 16, color: color),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class _Search extends StatefulWidget {
  const _Search();

  @override
  State<_Search> createState() => _SearchState();
}

class _SearchState extends State<_Search> {
  // Starts from the cubit, as the field is rebuilt when the devices disappear and return
  late final _controller = TextEditingController(
    text: context.read<DeviceFilterCubit>().state.search,
  );

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  // The cubit owns the search; this follows it when it changes elsewhere
  @override
  Widget build(BuildContext context) => BlocListener<DeviceFilterCubit, DeviceFilterState>(
    listenWhen: (_, current) => current.search != _controller.text,
    listener: (_, state) => _controller.text = state.search,
    child: TextField(
      controller: _controller,
      decoration: InputDecoration(
        hintText: 'Search devices',
        prefixIcon: const Padding(
          padding: EdgeInsetsDirectional.only(start: Spacing.md, end: Spacing.xs),
          child: Icon(Icons.search, size: 20),
        ),
        suffixIcon: ValueListenableBuilder(
          valueListenable: _controller,
          builder: (context, value, _) => value.text.isEmpty
              ? const SizedBox.shrink()
              : IconButton(
                  icon: const Icon(Icons.clear, size: 20),
                  tooltip: 'Clear search',
                  onPressed: context.read<DeviceFilterCubit>().clearSearch,
                ),
        ),
      ),
      textInputAction: .search,
      onChanged: context.read<DeviceFilterCubit>().search,
      onTapOutside: (_) => FocusScope.of(context).unfocus(),
    ),
  );
}

class _Filters extends StatelessWidget {
  const _Filters();

  @override
  Widget build(BuildContext context) {
    final devices = context.select((DevicesBloc bloc) => bloc.state.devices);
    final DeviceFilterState(:type, :search, :unreachableOnly) = context
        .watch<DeviceFilterCubit>()
        .state;
    final counts = matchCountsFor(devices, search, unreachableOnly: unreachableOnly);
    final selected = effectiveFilter(type, counts);

    return DeviceFilterBar(
      filters: availableFilters(counts),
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
    final DeviceFilterState(:type, :search, :unreachableOnly) = context
        .watch<DeviceFilterCubit>()
        .state;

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

        final counts = matchCountsFor(devices, search, unreachableOnly: unreachableOnly);
        final sections = sectionsFor(
          devices,
          groups,
          effectiveFilter(type, counts),
          search: search,
          unreachableOnly: unreachableOnly,
        );
        if (sections.isEmpty) {
          return _NoMatches(search: search.trim());
        }

        return Clock(
          builder: (context, now) => Column(
            crossAxisAlignment: .stretch,
            spacing: Spacing.xl,
            children: [
              for (final section in sections)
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
          DeviceTile(
            device,
            now: now,
            key: Key(device.id),
            onTap: () => context.go('/devices/${Uri.encodeComponent(device.id)}'),
          ),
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
  Widget build(BuildContext context) => const _EmptyState(
    icon: Icons.devices_other_outlined,
    title: 'No devices yet',
    message: 'Devices show up here as soon as Hearth discovers them.',
  );
}

/// Search yields no results.
class _NoMatches extends StatelessWidget {
  const _NoMatches({required this.search});

  final String search;

  @override
  Widget build(BuildContext context) => _EmptyState(
    icon: Icons.search_off,
    title: 'No matches for "$search"',
    message: 'Check the spelling, or try part of the name.',
    action: TextButton(
      onPressed: () => context.read<DeviceFilterCubit>().clearSearch(),
      child: const Text('Clear search'),
    ),
  );
}

class _EmptyState extends StatelessWidget {
  const _EmptyState({required this.icon, required this.title, required this.message, this.action});

  final IconData icon;
  final String title;
  final String message;
  final Widget? action;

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
                child: Icon(icon, color: scheme.onSurfaceVariant),
              ),
            ),
            const SizedBox(height: Spacing.xs),
            Text(title, textAlign: .center, style: theme.textTheme.titleMedium),
            Text(
              message,
              textAlign: .center,
              style: theme.textTheme.bodyMedium?.copyWith(color: scheme.onSurfaceVariant),
            ),
            ?action,
          ],
        ),
      ),
    );
  }
}
