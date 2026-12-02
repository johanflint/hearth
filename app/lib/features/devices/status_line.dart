import 'package:hearth_app/theme/dimensions.dart';
import 'package:material_ui/material_ui.dart';

class StatusLine extends StatelessWidget {
  const StatusLine(this.text, {super.key, required this.status});

  final String text;
  final Widget status;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);

    return Row(
      spacing: Spacing.sm,
      children: [
        status,
        Flexible(
          child: Text(
            text,
            style: theme.textTheme.bodyMedium?.copyWith(color: theme.colorScheme.onSurfaceVariant),
          ),
        ),
      ],
    );
  }
}
