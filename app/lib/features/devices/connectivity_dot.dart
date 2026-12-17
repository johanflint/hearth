import 'package:hearth_app/domain/property_key.dart';
import 'package:hearth_app/theme/hearth_colors.dart';
import 'package:material_ui/material_ui.dart';

class ConnectivityDot extends StatelessWidget {
  const ConnectivityDot(this.connectivity, {super.key});

  final Connectivity connectivity;

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).extension<HearthColors>()!;
    final scheme = Theme.of(context).colorScheme;

    final color = switch (connectivity) {
      .connected => colors.success,
      .issues => colors.warning,
      .disconnected => scheme.error,
      .unknown => scheme.outline,
    };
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

extension ConnectivityLabel on Connectivity {
  String get label => switch (this) {
    .connected => 'Connected',
    .issues => 'Connection issues',
    .disconnected => 'Unreachable',
    .unknown => 'Unknown',
  };
}
