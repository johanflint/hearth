import 'package:hearth_app/theme/dimensions.dart';
import 'package:material_ui/material_ui.dart';

class EmptyState extends StatelessWidget {
  const EmptyState({
    super.key,
    required this.icon,
    required this.title,
    required this.message,
    this.action,
  });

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
