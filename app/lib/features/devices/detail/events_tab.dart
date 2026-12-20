import 'package:collection/collection.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/log_event.dart';
import 'package:hearth_app/domain/property.dart';
import 'package:hearth_app/domain/property_value.dart';
import 'package:hearth_app/features/devices/detail/device_events_bloc.dart';
import 'package:hearth_app/features/devices/detail/event_log_filter.dart';
import 'package:hearth_app/features/devices/detail/event_log_filter_cubit.dart';
import 'package:hearth_app/features/devices/detail/event_log_filter_extension.dart';
import 'package:hearth_app/features/devices/empty_state.dart';
import 'package:hearth_app/features/devices/filter_bar.dart';
import 'package:hearth_app/features/devices/icon_tile.dart';
import 'package:hearth_app/features/devices/placeholder_card.dart';
import 'package:hearth_app/features/devices/property_extension.dart';
import 'package:hearth_app/theme/dimensions.dart';
import 'package:hearth_app/theme/hearth_colors.dart';
import 'package:hearth_app/widgets/clock.dart';
import 'package:hearth_app/widgets/section.dart';
import 'package:material_ui/material_ui.dart' hide ColorProperty;

class EventsTab extends StatelessWidget {
  const EventsTab({super.key, required this.device});

  final Device device;

  @override
  Widget build(BuildContext context) {
    return MultiBlocProvider(
      providers: [
        BlocProvider(
          create: (context) =>
              DeviceEventsBloc(context.read(), deviceId: device.id)
                ..add(const DeviceEventsStarted()),
        ),
        BlocProvider(create: (_) => EventLogFilterCubit(const EventLogFilterState())),
      ],
      child: _EventLog(device: device),
    );
  }
}

class _EventLog extends StatelessWidget {
  const _EventLog({required this.device});

  final Device device;

  @override
  Widget build(BuildContext context) {
    final state = context.watch<DeviceEventsBloc>().state;

    if (state.events.isEmpty) {
      return switch (state.status) {
        .initial || .loading => Semantics(
          label: 'Loading events',
          child: const PlaceholderCard(titleWidths: [180, 140, 200], tileSize: 36),
        ),
        .failed => EmptyState(
          icon: Icons.cloud_off_outlined,
          title: "Couldn't load the events",
          message: 'Check the connection to Hearth and try again.',
          action: TextButton(
            onPressed: () => context.read<DeviceEventsBloc>().add(const DeviceEventsStarted()),
            child: const Text('Try again'),
          ),
        ),
        .loaded => const EmptyState(
          icon: Icons.history,
          title: 'No events yet',
          message: "This device's changes and failed commands show up here as they happen.",
        ),
      };
    }

    final EventLogFilterState(:type) = context.watch<EventLogFilterCubit>().state;
    final counts = countsFor(state.events);
    final filters = availableFilters(counts);
    final selected = effectiveFilter(type, counts);
    final visible = visibleEvents(state.events, selected);
    return Clock(
      builder: (context, now) => Column(
        crossAxisAlignment: .stretch,
        spacing: Spacing.xl,
        children: [
          // With a single kind of event, its filter shows the same events as All
          if (filters.length > 2) _Filters(filters: filters, counts: counts, selected: selected),
          for (final MapEntry(key: day, value: events)
              in visible.groupListsBy((event) => DateUtils.dateOnly(event.at.toLocal())).entries)
            Section(
              title: _dayLabel(context, day, now),
              child: Card(
                margin: EdgeInsets.zero,
                child: Column(
                  children: ListTile.divideTiles(
                    context: context,
                    tiles: [for (final event in events) _EventTile(event, device: device)],
                  ).toList(),
                ),
              ),
            ),
          ?_olderFooter(context, state),
        ],
      ),
    );
  }

  String _dayLabel(BuildContext context, DateTime day, DateTime now) {
    final today = DateUtils.dateOnly(now);
    if (day == today) {
      return 'Today';
    }
    if (day == DateUtils.addDaysToDate(today, -1)) {
      return 'Yesterday';
    }

    final localizations = MaterialLocalizations.of(context);
    return day.year == today.year
        ? localizations.formatMediumDate(day)
        : localizations.formatFullDate(day);
  }

  Widget? _olderFooter(BuildContext context, DeviceEventsState state) {
    void requestOlder() => context.read<DeviceEventsBloc>().add(const OlderDeviceEventsRequested());

    return switch (state.olderStatus) {
      .loading => const Center(
        child: SizedBox.square(dimension: 24, child: CircularProgressIndicator(strokeWidth: 2)),
      ),
      .failed => Center(
        child: TextButton.icon(
          onPressed: requestOlder,
          icon: const Icon(Icons.refresh),
          label: const Text("Couldn't load older events, try again"),
        ),
      ),
      .loaded when state.nextBefore != null => Center(
        child: TextButton(onPressed: requestOlder, child: const Text('Load older')),
      ),
      .initial || .loaded => null,
    };
  }
}

class _Filters extends StatelessWidget {
  const _Filters({required this.filters, required this.counts, required this.selected});

  final List<EventLogFilter> filters;
  final Map<EventLogFilter, int> counts;
  final EventLogFilter selected;

  @override
  Widget build(BuildContext context) => FilterBar(
    filters: filters,
    counts: counts,
    selected: selected,
    label: (filter) => filter.toLabel(),
    onSelected: context.read<EventLogFilterCubit>().select,
  );
}

class _EventTile extends StatelessWidget {
  const _EventTile(this.event, {required this.device});

  final LogEvent event;
  final Device device;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final scheme = theme.colorScheme;
    final property = switch (event) {
      PropertyChangedEvent(:final propertyName) => device.properties[propertyName],
      _ => null,
    };

    final (icon, highlight) = switch (event) {
      PropertyChangedEvent(:final newValue) => (
        _propertyIcon(property?.type),
        _highlight(context, property?.type, newValue),
      ),
      CommandFailedEvent() => (Icons.error_outline, scheme.error),
      FlowFailedEvent() => (Icons.alt_route, scheme.error),
    };

    return ListTile(
      leading: IconTile(
        icon: icon,
        color: highlight ?? scheme.onSurfaceVariant,
        lit: highlight != null,
        size: 36,
        iconSize: 20,
      ),
      title: Text(_title(event), maxLines: 1, overflow: .ellipsis),
      subtitle: Text(_subtitle(context, event, property), maxLines: 2, overflow: .ellipsis),
      trailing: Text(
        _time(context, event.at),
        style: theme.textTheme.bodySmall?.copyWith(color: scheme.onSurfaceVariant),
      ),
    );
  }
}

IconData _propertyIcon(PropertyType? type) => switch (type) {
  .batteryLevel => Icons.battery_std_outlined,
  .batteryState => Icons.battery_std_outlined,
  .brightness => Icons.brightness_6_outlined,
  .button => Icons.settings_remote_outlined,
  .buttonLastChanged => Icons.settings_remote_outlined,
  .color => Icons.palette_outlined,
  .colorTemperature => Icons.wb_incandescent_outlined,
  .contactSensor => Icons.door_front_door_outlined,
  .contactSensorLastChanged => Icons.door_front_door_outlined,
  .connectivity => Icons.wifi_outlined,
  .enabled => Icons.power_settings_new,
  .illuminance => Icons.light_mode_outlined,
  .illuminanceLastChanged => Icons.light_mode_outlined,
  .motion => Icons.directions_walk_outlined,
  .motionLastChanged => Icons.directions_walk_outlined,
  .motionSensitivity => Icons.tune,
  .on => Icons.power_settings_new,
  .presence => Icons.sensor_occupied_outlined,
  .tampered => Icons.gpp_maybe_outlined,
  .tamperedLastChanged => Icons.gpp_maybe_outlined,
  .temperature => Icons.thermostat_outlined,
  .temperatureLastChanged => Icons.thermostat_outlined,
  .unknown || null => Icons.bolt_outlined,
};

/// The colour of a change worth noticing; null for a routine one.
Color? _highlight(BuildContext context, PropertyType? type, PropertyValue? value) {
  final theme = Theme.of(context);
  final scheme = theme.colorScheme;
  return switch ((type, value)) {
    (.connectivity, EnumValue(value: 'issues')) => theme.extension<HearthColors>()!.warning,
    (.connectivity, EnumValue(value: 'disconnected')) ||
    (.tampered, BooleanValue(value: true)) => scheme.error,
    (.on || .motion || .presence, BooleanValue(value: true)) ||
    (.contactSensor, EnumValue(value: 'open')) => scheme.primary,
    _ => null,
  };
}

String _title(LogEvent event) => switch (event) {
  PropertyChangedEvent(:final propertyName) => propertyName,
  CommandFailedEvent(:final reason) => switch (reason) {
    .timeout => 'Command timed out',
    .unreachable => 'Device unreachable',
    .rateLimited => 'Command rate limited',
    .rejected => 'Command rejected',
    .unknown => 'Command failed',
  },
  FlowFailedEvent(:final flowId) => 'Flow "$flowId" failed',
};

String _subtitle(BuildContext context, LogEvent event, Property? property) => switch (event) {
  PropertyChangedEvent(oldValue: null, :final newValue) => _value(context, newValue, property),
  PropertyChangedEvent(:final oldValue?, :final newValue) =>
    '${_value(context, oldValue, property)} → ${_value(context, newValue, property)}',
  CommandFailedEvent(:final detail) || FlowFailedEvent(:final detail) => detail,
};

String _value(BuildContext context, PropertyValue? value, Property? property) => switch (value) {
  BooleanValue(:final value) => '$value',
  ColorValue(:final x, :final y) => '${x.toStringAsFixed(3)}, ${y.toStringAsFixed(3)}',
  DateTimeValue(:final value) => _time(context, value),
  EnumValue(:final value) => value,
  final NumberValue number => number.format(_unit(property), decimals: 2),
  null => 'none',
};

Unit _unit(Property? property) => switch (property) {
  NumberProperty(:final unit) => unit,
  _ => .none,
};

String _time(BuildContext context, DateTime at) =>
    MaterialLocalizations.of(context).formatTimeOfDay(
      TimeOfDay.fromDateTime(at.toLocal()),
      alwaysUse24HourFormat: MediaQuery.alwaysUse24HourFormatOf(context),
    );
