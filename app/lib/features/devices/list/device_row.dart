import 'package:hearth_app/theme/dimensions.dart';
import 'package:material_ui/material_ui.dart';

class DeviceRow extends StatelessWidget {
  const DeviceRow({
    super.key,
    required this.icon,
    required this.color,
    required this.lit,
    required this.name,
    required this.subtitle,
    required this.trailing,
    this.onTap,
  });

  final IconData icon;
  final Color color;
  final bool lit;
  final String name;
  final Widget subtitle;
  final Widget trailing;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final foreground = lit ? color : theme.colorScheme.onSurfaceVariant;

    return MergeSemantics(
      child: InkWell(
        onTap: onTap,
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: Spacing.lg, vertical: Spacing.md),
          child: Row(
            spacing: Spacing.md,
            children: [
              DecoratedBox(
                decoration: BoxDecoration(
                  color: lit
                      ? color.withValues(alpha: 0.2)
                      : theme.colorScheme.surfaceContainerHighest,
                  borderRadius: BorderRadius.circular(Radii.control),
                ),
                child: SizedBox.square(dimension: 44, child: Icon(icon, color: foreground)),
              ),
              Expanded(
                child: Column(
                  crossAxisAlignment: .start,
                  spacing: Spacing.xs,
                  children: [
                    Text(name, style: theme.textTheme.titleMedium),
                    subtitle,
                  ],
                ),
              ),
              trailing,
            ],
          ),
        ),
      ),
    );
  }
}
