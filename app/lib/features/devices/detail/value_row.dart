import 'package:hearth_app/theme/dimensions.dart';
import 'package:material_ui/material_ui.dart';

class ValueRow extends StatelessWidget {
  const ValueRow({super.key, required this.label, required this.value, this.leading});

  final String label;
  final String value;

  /// Shown just before the value, such as a colour swatch.
  final Widget? leading;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);

    return Padding(
      padding: const EdgeInsets.symmetric(vertical: Spacing.sm),
      child: Row(
        spacing: Spacing.sm,
        children: [
          Text(
            label,
            style: theme.textTheme.bodyLarge?.copyWith(color: theme.colorScheme.onSurfaceVariant),
          ),
          Expanded(
            child: Row(
              mainAxisAlignment: .end,
              spacing: Spacing.sm,
              children: [
                ?leading,
                Flexible(
                  child: Text(value, textAlign: .end, style: theme.textTheme.bodyLarge),
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}
