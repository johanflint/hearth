import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:hearth_app/features/devices/devices_bloc.dart';
import 'package:hearth_app/theme/hearth_colors.dart';
import 'package:hearth_app/theme/spacing.dart';
import 'package:material_ui/material_ui.dart';

class DevicesPage extends StatelessWidget {
  const DevicesPage({super.key});

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      body: SafeArea(
        child: SingleChildScrollView(
          padding: Spacing.page,
          child: Center(
            child: ConstrainedBox(
              constraints: const BoxConstraints(maxWidth: Layout.contentMaxWidth),
              child: const Column(
                crossAxisAlignment: .stretch,
                spacing: Spacing.xl,
                children: [_Header()],
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _Header extends StatelessWidget {
  const _Header();

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = theme.extension<HearthColors>()!;

    return Column(
      crossAxisAlignment: .start,
      spacing: Spacing.xs,
      children: [
        Semantics(header: true, child: Text('Devices', style: theme.textTheme.headlineLarge)),
        BlocSelector<DevicesBloc, DevicesState, (ConnectionStatus, int)>(
          selector: (state) => (state.status, state.devices.length),
          builder: (context, selected) {
            final (status, count) = selected;
            final devices = count == 1 ? '1 device' : '$count devices';
            final (text, color) = switch (status) {
              .connecting => ('Connecting…', theme.colorScheme.onSurfaceVariant),
              .live => (devices, theme.colorScheme.onSurfaceVariant),
              .reconnecting => ('$devices · reconnecting…', colors.warning),
            };
            return Text(text, style: theme.textTheme.bodyLarge?.copyWith(color: color));
          },
        ),
      ],
    );
  }
}
