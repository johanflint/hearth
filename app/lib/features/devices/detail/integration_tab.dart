import 'package:hearth_app/domain/device.dart';
import 'package:material_ui/material_ui.dart';

class IntegrationTab extends StatelessWidget {
  const IntegrationTab({super.key, required this.device});

  final Device device;

  @override
  Widget build(BuildContext context) {
    return Card(
      margin: EdgeInsets.zero,
      child: Column(
        children: ListTile.divideTiles(
          context: context,
          tiles: [
            _IntegrationTile(title: 'Integration', value: device.integrationId ?? '—'),
            _IntegrationTile(title: 'Manufacturer', value: device.manufacturer),
            _IntegrationTile(title: 'Model', value: device.modelId),
            _IntegrationTile(title: 'Product', value: device.productName),
          ],
        ).toList(),
      ),
    );
  }
}

class _IntegrationTile extends StatelessWidget {
  const _IntegrationTile({required this.title, required this.value});

  final String title;
  final String value;

  @override
  Widget build(BuildContext context) => ListTile(
    title: Text(title),
    trailing: ConstrainedBox(
      constraints: BoxConstraints(maxWidth: MediaQuery.sizeOf(context).width * 0.5),
      child: Text(value, style: Theme.of(context).textTheme.bodyLarge),
    ),
  );
}
