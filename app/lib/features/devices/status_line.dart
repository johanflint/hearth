import 'package:hearth_app/theme/dimensions.dart';
import 'package:material_ui/material_ui.dart';

class StatusLine extends StatelessWidget {
  const StatusLine(this.text, {super.key, required this.status, this.style});

  final String text;
  final Widget status;
  final TextStyle? style;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final textStyle = style ?? theme.textTheme.bodyMedium;

    return Row(
      mainAxisSize: .min,
      spacing: Spacing.sm,
      children: [
        status,
        Flexible(
          child: Text(text, style: textStyle?.copyWith(color: theme.colorScheme.onSurfaceVariant)),
        ),
      ],
    );
  }
}
