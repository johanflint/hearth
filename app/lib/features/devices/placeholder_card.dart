import 'package:hearth_app/theme/dimensions.dart';
import 'package:material_ui/material_ui.dart';

/// Placeholder rows in the shape of a card of tiles, shown while the real ones load.
/// Stays quiet: no spinner, no text.
class PlaceholderCard extends StatelessWidget {
  const PlaceholderCard({super.key, required this.titleWidths, this.tileSize = 44});

  /// A row per width; differing widths read as content rather than a table.
  final List<double> titleWidths;
  final double tileSize;

  @override
  Widget build(BuildContext context) => ExcludeSemantics(
    child: Card(
      margin: EdgeInsets.zero,
      child: Column(
        children: [
          for (final (index, width) in titleWidths.indexed) ...[
            if (index > 0) const Divider(height: 1, indent: Spacing.lg, endIndent: Spacing.lg),
            _PlaceholderRow(titleWidth: width, tileSize: tileSize),
          ],
        ],
      ),
    ),
  );
}

class _PlaceholderRow extends StatelessWidget {
  const _PlaceholderRow({required this.titleWidth, required this.tileSize});

  final double titleWidth;
  final double tileSize;

  @override
  Widget build(BuildContext context) {
    final color = Theme.of(context).colorScheme.surfaceContainerHighest;
    Widget bar(double width, double height) => DecoratedBox(
      decoration: BoxDecoration(color: color, borderRadius: BorderRadius.circular(height / 2)),
      child: SizedBox(width: width, height: height),
    );

    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: Spacing.lg, vertical: Spacing.md),
      child: Row(
        spacing: Spacing.md,
        children: [
          DecoratedBox(
            decoration: BoxDecoration(
              color: color,
              borderRadius: BorderRadius.circular(Radii.control),
            ),
            child: SizedBox.square(dimension: tileSize),
          ),
          Column(
            crossAxisAlignment: .start,
            spacing: Spacing.sm,
            children: [bar(titleWidth, 14), bar(72, 10)],
          ),
        ],
      ),
    );
  }
}
