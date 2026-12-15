import 'package:hearth_app/features/devices/icon_tile.dart';
import 'package:hearth_app/theme/dimensions.dart';
import 'package:material_ui/material_ui.dart';

/// The device's state at a glance: what it is doing and since when.
class StatusCard extends StatelessWidget {
  const StatusCard({
    super.key,
    required this.icon,
    required this.color,
    required this.lit,
    required this.title,
    this.subtitle,
  });

  final IconData icon;
  final Color color;
  final bool lit;
  final String title;
  final String? subtitle;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);

    return Card(
      child: Padding(
        padding: const EdgeInsets.all(Spacing.lg),
        child: MergeSemantics(
          child: Row(
            spacing: Spacing.lg,
            children: [
              IconTile(icon: icon, color: color, lit: lit, size: 56, iconSize: 28),
              Expanded(
                child: Column(
                  crossAxisAlignment: .start,
                  spacing: Spacing.xs,
                  children: [
                    Text(title, style: theme.textTheme.headlineMedium),
                    if (subtitle case final subtitle?)
                      Text(
                        subtitle,
                        style: theme.textTheme.bodyLarge?.copyWith(
                          color: theme.colorScheme.onSurfaceVariant,
                        ),
                      ),
                  ],
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
