import 'package:hearth_app/features/devices/detail/event_log_filter.dart';
import 'package:hearth_app/features/devices/detail/event_log_filter_extension.dart';
import 'package:hearth_app/theme/dimensions.dart';
import 'package:material_ui/material_ui.dart';

class EventLogFilterBar extends StatelessWidget {
  const EventLogFilterBar({
    super.key,
    required this.filters,
    required this.counts,
    required this.selected,
    required this.onSelected,
  });

  /// The filters to show, in order.
  final List<EventLogFilter> filters;
  final Map<EventLogFilter, int> counts;
  final EventLogFilter selected;
  final ValueChanged<EventLogFilter> onSelected;

  @override
  Widget build(BuildContext context) {
    return SingleChildScrollView(
      scrollDirection: .horizontal,
      child: Row(
        spacing: Spacing.sm,
        children: [
          for (final filter in filters)
            _CountPill(
              label: filter.toLabel(),
              count: counts[filter] ?? 0,
              selected: filter == selected,
              onSelected: () => onSelected(filter),
            ),
        ],
      ),
    );
  }
}

class _CountPill extends StatelessWidget {
  const _CountPill({
    required this.label,
    required this.count,
    required this.selected,
    required this.onSelected,
  });

  final String label;
  final int count;
  final bool selected;
  final VoidCallback onSelected;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final labelStyle = theme.chipTheme.labelStyle;

    // The count draws less attention than the label
    return ChoiceChip(
      selected: selected,
      onSelected: (_) => onSelected(),
      label: Text.rich(
        TextSpan(
          children: [
            TextSpan(text: label),
            const TextSpan(text: ' '),
            TextSpan(
              text: '$count',
              style: labelStyle?.copyWith(
                fontSize: 12,
                color: (selected ? theme.colorScheme.onPrimary : theme.colorScheme.onSurfaceVariant)
                    .withValues(alpha: 0.8),
              ),
            ),
          ],
        ),
      ),
    );
  }
}
