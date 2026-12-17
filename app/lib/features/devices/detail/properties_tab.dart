import 'package:collection/collection.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/property.dart';
import 'package:hearth_app/features/devices/date_time_extension.dart';
import 'package:hearth_app/features/devices/empty_state.dart';
import 'package:hearth_app/features/devices/property_extension.dart';
import 'package:hearth_app/theme/dimensions.dart';
import 'package:hearth_app/widgets/clock.dart';
import 'package:hearth_app/widgets/section.dart';
import 'package:material_ui/material_ui.dart' hide ColorProperty;

class PropertiesTab extends StatelessWidget {
  const PropertiesTab({super.key, required this.device});

  final Device device;

  @override
  Widget build(BuildContext context) {
    final properties = device.properties.values.sorted((a, b) => compareNatural(a.name, b.name));
    if (properties.isEmpty) {
      return const EmptyState(
        icon: Icons.list_alt_outlined,
        title: 'No properties',
        message: "This device doesn't report any properties.",
      );
    }

    final writable = properties.where((p) => !p.readonly).toList();
    final readonly = properties.where((p) => p.readonly).toList();

    return Clock(
      builder: (context, now) {
        return Column(
          crossAxisAlignment: .stretch,
          spacing: Spacing.xl,
          children: [
            if (writable.isNotEmpty) _Section(title: 'Writable', properties: writable, now: now),
            if (readonly.isNotEmpty) _Section(title: 'Read-only', properties: readonly, now: now),
          ],
        );
      },
    );
  }
}

class _Section extends StatelessWidget {
  const _Section({required this.title, required this.properties, required this.now});

  final String title;
  final List<Property> properties;
  final DateTime now;

  @override
  Widget build(BuildContext context) {
    return Section(
      title: title,
      child: Card(
        margin: EdgeInsets.zero,
        child: Column(
          children: ListTile.divideTiles(
            context: context,
            tiles: [for (final property in properties) _PropertyTile(property, now: now)],
          ).toList(),
        ),
      ),
    );
  }
}

class _PropertyTile extends StatelessWidget {
  const _PropertyTile(this.property, {required this.now});

  final Property property;
  final DateTime now;

  @override
  Widget build(BuildContext context) => ListTile(
    title: Text(property.name),
    subtitle: Padding(
      padding: const EdgeInsets.only(top: Spacing.xs),
      child: Align(alignment: .centerLeft, child: _Tag(_kind(property))),
    ),
    trailing: Text(_value(property, now), style: Theme.of(context).textTheme.bodyLarge),
  );
}

class _Tag extends StatelessWidget {
  // ignore: unused_element_parameter, kept for highlighted tags such as RW
  const _Tag(this.label, {this.accent = false});

  final String label;
  final bool accent;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    final color = accent ? colors.primary : colors.onSurfaceVariant;

    return DecoratedBox(
      decoration: BoxDecoration(
        color: accent ? colors.primary.withValues(alpha: 0.12) : null,
        border: Border.all(
          color: accent ? colors.primary.withValues(alpha: 0.4) : colors.outlineVariant,
        ),
        borderRadius: BorderRadius.circular(Radii.tag),
      ),
      child: Padding(
        padding: Spacing.tag,
        child: Text(label, style: theme.textTheme.labelMedium?.copyWith(color: color)),
      ),
    );
  }
}

String _kind(Property property) => switch (property) {
  BooleanProperty() => 'Boolean',
  ColorProperty() => 'Color',
  DateTimeProperty() => 'Date and time',
  EnumValueProperty() => 'Enum',
  NumberProperty() => 'Number',
};

String _value(Property property, DateTime now) => switch (property) {
  BooleanProperty(:final value) => '$value',
  ColorProperty(:final x, :final y) => '${x.toStringAsFixed(3)}, ${y.toStringAsFixed(3)}',
  DateTimeProperty(:final value?) => value.timeAgo(now),
  EnumValueProperty(:final value?) => value,
  final NumberProperty numberProperty => numberProperty.format(decimals: 2) ?? '—',
  _ => '—',
};
