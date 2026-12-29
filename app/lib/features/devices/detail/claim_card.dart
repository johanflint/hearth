import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:hearth_app/domain/claim.dart';
import 'package:hearth_app/features/devices/claim_extension.dart';
import 'package:hearth_app/features/devices/detail/claim_release_cubit.dart';
import 'package:hearth_app/features/devices/icon_tile.dart';
import 'package:hearth_app/theme/dimensions.dart';
import 'package:hearth_app/theme/hearth_colors.dart';
import 'package:material_ui/material_ui.dart';

/// Why Hearth leaves a claimed device alone, with a way to release it.
class ClaimCard extends StatelessWidget {
  const ClaimCard({super.key, required this.claim});

  final Claim claim;

  @override
  Widget build(BuildContext context) {
    return BlocConsumer<ClaimReleaseCubit, ClaimReleaseStatus>(
      listenWhen: (_, status) => status == .failed || status == .forbidden,
      listener: (context, status) => ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(
          content: Text(
            status == .forbidden
                ? "You're not allowed to release claims"
                : "Couldn't release the claim",
          ),
        ),
      ),
      builder: (context, status) => switch (status) {
        .releasing || .released => const SizedBox.shrink(),
        // The card carries its own gap, so the overview doesn't jump twice while releasing
        _ => Padding(
          padding: const EdgeInsets.only(bottom: Spacing.md),
          child: _ClaimCard(claim: claim, onRelease: context.read<ClaimReleaseCubit>().release),
        ),
      },
    );
  }
}

class _ClaimCard extends StatelessWidget {
  const _ClaimCard({required this.claim, required this.onRelease});

  final Claim claim;
  final VoidCallback onRelease;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final warning = theme.extension<HearthColors>()!.warning;

    return Card(
      child: Padding(
        padding: const EdgeInsets.all(Spacing.lg),
        child: Row(
          crossAxisAlignment: .start,
          spacing: Spacing.md,
          children: [
            IconTile(icon: Icons.lock_outline, color: warning, lit: true, size: 40, iconSize: 20),
            Expanded(
              child: Column(
                crossAxisAlignment: .start,
                spacing: Spacing.xs,
                children: [
                  Text(_title(claim.origin), style: theme.textTheme.titleMedium),
                  Text(
                    _body(claim.origin),
                    style: theme.textTheme.bodyMedium?.copyWith(
                      color: theme.colorScheme.onSurfaceVariant,
                    ),
                  ),
                  const SizedBox(height: Spacing.sm),
                  FilledButton(onPressed: onRelease, child: const Text('Release')),
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }
}

String _title(ClaimOrigin origin) => switch (origin) {
  ExternalClaimOrigin() => 'Under manual control',
  FlowsClaimOrigin() => 'Held by ${origin.label}',
  UnknownClaimOrigin() => 'Claimed',
};

String _body(ClaimOrigin origin) => switch (origin) {
  ExternalClaimOrigin() ||
  UnknownClaimOrigin() => 'Flows are paused for this device until you release it.',
  FlowsClaimOrigin() => 'Other flows are paused for this device until you release it.',
};
