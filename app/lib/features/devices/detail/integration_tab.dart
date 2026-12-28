import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/integration.dart';
import 'package:hearth_app/domain/property_key.dart';
import 'package:hearth_app/features/devices/claim_extension.dart';
import 'package:hearth_app/features/devices/connectivity_dot.dart';
import 'package:hearth_app/features/devices/date_time_extension.dart';
import 'package:hearth_app/features/devices/property_extension.dart';
import 'package:hearth_app/theme/dimensions.dart';
import 'package:hearth_app/theme/hearth_colors.dart';
import 'package:hearth_app/widgets/clock.dart';
import 'package:hearth_app/widgets/section.dart';
import 'package:material_ui/material_ui.dart';

class IntegrationTab extends StatelessWidget {
  final Device device;

  final Integration? integration;
  const IntegrationTab({super.key, required this.device, required this.integration});

  @override
  Widget build(BuildContext context) {
    final gateways = integration?.gateways ?? const <Gateway>[];
    return Column(
      crossAxisAlignment: .stretch,
      spacing: Spacing.xl,
      children: [
        Card(
          margin: EdgeInsets.zero,
          child: Column(
            children: ListTile.divideTiles(
              context: context,
              tiles: [
                _IntegrationTile(
                  title: 'Integration',
                  value: integration?.name ?? device.integrationId ?? '—',
                ),
                _IntegrationTile(title: 'Manufacturer', value: device.manufacturer),
                _IntegrationTile(title: 'Model', value: device.modelId),
                _IntegrationTile(title: 'Product', value: device.productName),
                _IntegrationTile(title: 'Device ID', value: device.id),
              ],
            ).toList(),
          ),
        ),
        if (gateways.isNotEmpty)
          Section(
            title: 'Resource hierarchy',
            child: _ResourceHierarchy(integration: integration, device: device),
          ),
        Section(
          title: 'Diagnostics',
          child: Card(
            margin: EdgeInsets.zero,
            child: Column(
              children: ListTile.divideTiles(
                context: context,
                tiles: [
                  _IntegrationTile(
                    title: 'Connectivity',
                    value: device.connectivity.label,
                    color: device.connectivity.color(Theme.of(context)),
                  ),
                  if (device.lastSeen case final at?)
                    Clock(
                      builder: (context, now) =>
                          _IntegrationTile(title: 'Last communication', value: at.timeAgo(now)),
                    ),
                  if (device.property(PropertyKeys.batteryLevel)?.format() case final battery?)
                    _IntegrationTile(title: 'Battery', value: battery),
                  if (device.claimable)
                    switch (device.claim) {
                      null => const _IntegrationTile(title: 'Claim', value: 'None'),
                      final claim => Clock(
                        builder: (context, now) => _IntegrationTile(
                          title: 'Claim',
                          value: '${claim.origin.label} · ${claim.claimedAt.timeAgo(now)}',
                          color: Theme.of(context).extension<HearthColors>()!.warning,
                        ),
                      ),
                    },
                ],
              ).toList(),
            ),
          ),
        ),
      ],
    );
  }
}

class _IntegrationTile extends StatelessWidget {
  const _IntegrationTile({required this.title, required this.value, this.color});

  final String title;
  final String value;
  final Color? color;

  @override
  Widget build(BuildContext context) => ListTile(
    title: Text(title),
    trailing: ConstrainedBox(
      constraints: BoxConstraints(maxWidth: MediaQuery.sizeOf(context).width * 0.5),
      child: Text(value, style: Theme.of(context).textTheme.bodyLarge?.copyWith(color: color)),
    ),
  );
}

class _Resource extends StatelessWidget {
  const _Resource({required this.kind, required this.name, this.nested = false});

  final String kind;
  final String name;
  final bool nested;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final muted = TextStyle(color: theme.colorScheme.onSurfaceVariant);

    return Padding(
      padding: EdgeInsets.only(left: nested ? Spacing.sm : 0),
      child: Text.rich(
        TextSpan(
          children: [
            if (nested) TextSpan(text: '└ ', style: muted),
            TextSpan(text: '$kind '),
            TextSpan(text: name, style: muted),
          ],
        ),
        style: theme.textTheme.bodyMedium,
        semanticsLabel: '$kind $name',
      ),
    );
  }
}

class _ResourceHierarchy extends StatelessWidget {
  final Integration? integration;

  final Device device;
  const _ResourceHierarchy({required this.integration, required this.device});

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: Spacing.lg),
      child: Column(
        crossAxisAlignment: .start,
        spacing: Spacing.xs,
        children: [
          for (final gateway in integration?.gateways ?? <Gateway>[])
            _Resource(kind: 'gateway', name: gateway.id),
          _Resource(kind: 'device', name: device.name, nested: true),
        ],
      ),
    );
  }
}
