import 'package:hearth_app/theme/dimensions.dart';
import 'package:material_ui/material_ui.dart';

class Section extends StatelessWidget {
  const Section({super.key, required this.title, required this.child});

  final String title;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Column(
      crossAxisAlignment: .start,
      spacing: Spacing.sm,
      children: [
        Semantics(
          header: true,
          child: Text(
            title,
            style: theme.textTheme.labelLarge?.copyWith(color: theme.colorScheme.onSurfaceVariant),
          ),
        ),
        child,
      ],
    );
  }
}
