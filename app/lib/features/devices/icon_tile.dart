import 'package:hearth_app/theme/dimensions.dart';
import 'package:material_ui/material_ui.dart';

/// A device's icon on a rounded tile, tinted with [color] while [lit].
class IconTile extends StatelessWidget {
  const IconTile({
    super.key,
    required this.icon,
    required this.color,
    required this.lit,
    this.size = 44,
    this.iconSize,
  });

  final IconData icon;
  final Color color;
  final bool lit;
  final double size;
  final double? iconSize;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;

    return DecoratedBox(
      decoration: BoxDecoration(
        color: lit ? color.withValues(alpha: 0.2) : scheme.surfaceContainerHighest,
        borderRadius: BorderRadius.circular(Radii.control),
      ),
      child: SizedBox.square(
        dimension: size,
        child: Icon(icon, size: iconSize, color: lit ? color : scheme.onSurfaceVariant),
      ),
    );
  }
}
