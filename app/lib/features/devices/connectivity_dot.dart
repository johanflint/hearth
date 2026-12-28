import 'package:hearth_app/domain/property_key.dart';
import 'package:hearth_app/theme/hearth_colors.dart';
import 'package:material_ui/material_ui.dart';

class ConnectivityDot extends StatelessWidget {
  const ConnectivityDot(this.connectivity, {super.key});

  final Connectivity connectivity;

  @override
  Widget build(BuildContext context) {
    final color = connectivity.color(Theme.of(context));
    final filled = connectivity != .unknown;

    return DecoratedBox(
      decoration: BoxDecoration(
        shape: BoxShape.circle,
        color: filled ? color : null,
        border: filled ? null : Border.all(color: color, width: 1.5),
      ),
      child: const SizedBox.square(dimension: 6),
    );
  }
}

extension ConnectivityStyle on Connectivity {
  String get label => switch (this) {
    .connected => 'Connected',
    .issues => 'Connection issues',
    .disconnected => 'Unreachable',
    .unknown => 'Unknown',
  };

  Color color(ThemeData theme) => switch (this) {
    .connected => theme.extension<HearthColors>()!.success,
    .issues => theme.extension<HearthColors>()!.warning,
    .disconnected => theme.colorScheme.error,
    .unknown => theme.colorScheme.outline,
  };
}
