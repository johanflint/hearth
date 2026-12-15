import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:go_router/go_router.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/features/devices/devices_bloc.dart';
import 'package:hearth_app/features/devices/empty_state.dart';
import 'package:hearth_app/theme/dimensions.dart';
import 'package:material_ui/material_ui.dart';

class DeviceDetailPage extends StatelessWidget {
  const DeviceDetailPage({required this.deviceId, super.key});

  final String deviceId;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);

    return BlocSelector<DevicesBloc, DevicesState, (ConnectionStatus, Device?)>(
      selector: (state) => (state.status, state.devices[deviceId]),
      builder: (context, selected) {
        final (status, device) = selected;

        return Scaffold(
          appBar: AppBar(
            automaticallyImplyLeading: false,
            leadingWidth: MediaQuery.textScalerOf(context)
                .scale(112), // the default 56 is too narrow for the label
            leading: Align(
              alignment: .centerLeft,
              child: TextButton.icon(
                onPressed: () => context.canPop() ? context.pop() : context.go('/devices'),
                icon: const Icon(Icons.chevron_left),
                label: const Text('Devices'),
              ),
            ),
          ),
          body: SafeArea(
            child: switch (device) {
              null when status == .live => const _NotFound(),
              null => const _Loading(),
              final device => SingleChildScrollView(
                padding: Spacing.page,
                child: Text(device.name, style: theme.textTheme.headlineLarge),
              ),
            },
          ),
        );
      },
    );
  }
}

class _NotFound extends StatelessWidget {
  const _NotFound();

  @override
  Widget build(BuildContext context) => SingleChildScrollView(
    padding: Spacing.page,
    child: EmptyState(
      icon: Icons.search_off,
      title: 'Device not found',
      message: 'It may have been removed, or the link is wrong.',
      action: TextButton(
        onPressed: () => context.go('/devices'),
        child: const Text('Back to devices'),
      ),
    ),
  );
}

class _Loading extends StatelessWidget {
  const _Loading();

  @override
  Widget build(BuildContext context) => const Center(child: CircularProgressIndicator());
}
