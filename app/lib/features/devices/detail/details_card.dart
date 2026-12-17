import 'package:hearth_app/features/devices/detail/value_row.dart';
import 'package:hearth_app/theme/dimensions.dart';
import 'package:material_ui/material_ui.dart';

/// A card of [ValueRow]s. Callers leave it out when there are no rows.
class DetailsCard extends StatelessWidget {
  const DetailsCard({super.key, required this.rows});

  final List<Widget> rows;

  @override
  Widget build(BuildContext context) => Card(
    child: Padding(
      // Each row adds Spacing.sm above and below, which makes Spacing.lg at the edges.
      padding: const EdgeInsets.symmetric(horizontal: Spacing.lg, vertical: Spacing.sm),
      child: Column(crossAxisAlignment: .stretch, children: rows),
    ),
  );
}
