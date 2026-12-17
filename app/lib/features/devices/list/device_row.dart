import 'package:hearth_app/features/devices/icon_tile.dart';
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

    return MergeSemantics(
      child: InkWell(
        onTap: onTap,
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: Spacing.lg, vertical: Spacing.md),
          child: Row(
            spacing: Spacing.md,
            children: [
              IconTile(icon: icon, color: color, lit: lit),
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
