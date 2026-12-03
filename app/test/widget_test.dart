import 'dart:async';
import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/core/device_repository.dart';
import 'package:hearth_app/core/hearth_client.dart';
import 'package:hearth_app/features/devices/devices_page.dart';
import 'package:hearth_app/main.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:material_ui/material_ui.dart';

/// Serves one snapshot with a device per given connectivity, then stays connected silently.
DeviceRepository repositoryWith(List<String> connectivities, {String type = 'light'}) {
  final devices = [
    for (final (index, connectivity) in connectivities.indexed)
      {
        'id': 'device-$index',
        'type': type,
        'manufacturer': 'Signify',
        'modelId': 'LCA001',
        'productName': 'Hue color lamp',
        'name': 'Light $index',
        'claimable': false,
        'properties': [
          {
            'name': 'connectivity',
            'propertyType': 'connectivity',
            'readonly': true,
            'kind': 'enum',
            'value': connectivity,
            'allowedValues': ['connected', 'issues', 'disconnected', 'unknown'],
          },
        ],
      },
  ];
  final snapshot = 'event: snapshot\ndata: ${jsonEncode({'devices': devices})}\n\n';

  return DeviceRepository(
    HearthClient(
      baseUrl: Uri.parse('http://hearth.local:8080'),
      token: 'secret',
      client: MockClient.streaming((_, _) async {
        final body = Stream<List<int>>.multi((controller) => controller.add(utf8.encode(snapshot)));
        return http.StreamedResponse(body, 200);
      }),
    ),
  );
}

Future<void> pumpApp(WidgetTester tester, DeviceRepository repository) =>
    tester.pumpWidget(App(deviceRepository: repository));

// Removing the app closes the bloc, which cancels the connection and its idle timer. This has to
// happen in the test body, as pending timers are verified before teardowns run.
Future<void> unmountApp(WidgetTester tester) async {
  await tester.pumpWidget(const SizedBox());
  await tester.pump();
}

void main() {
  testWidgets('shows the devices page with its title', (tester) async {
    await pumpApp(tester, repositoryWith([]));

    expect(find.byType(DevicesPage), findsOneWidget);
    final headline = Theme.of(tester.element(find.byType(DevicesPage))).textTheme.headlineLarge;
    expect(
      find.byWidgetPredicate(
        (widget) => widget is Text && widget.data == 'Devices' && widget.style == headline,
      ),
      findsOneWidget,
    );

    await unmountApp(tester);
  });

  testWidgets('shows the device count once connected', (tester) async {
    await pumpApp(tester, repositoryWith(['connected', 'connected']));
    await tester.pump();

    expect(find.text('2 devices'), findsOneWidget);

    await unmountApp(tester);
  });

  testWidgets('shows how many devices are unreachable', (tester) async {
    await pumpApp(tester, repositoryWith(['connected', 'disconnected', 'issues']));
    await tester.pump();

    expect(find.textContaining('3 devices'), findsOneWidget);
    expect(find.textContaining('1 unreachable'), findsOneWidget);

    await unmountApp(tester);
  });

  testWidgets('lists a device of an unknown type by its product name', (tester) async {
    await pumpApp(tester, repositoryWith(['connected'], type: 'toaster'));
    await tester.pump();

    expect(find.text('Light 0'), findsOneWidget);
    expect(find.text('Hue color lamp'), findsOneWidget);

    await unmountApp(tester);
  });

  testWidgets('follows the system brightness', (tester) async {
    addTearDown(tester.platformDispatcher.clearPlatformBrightnessTestValue);

    tester.platformDispatcher.platformBrightnessTestValue = Brightness.dark;
    await pumpApp(tester, repositoryWith([]));
    expect(Theme.of(tester.element(find.byType(DevicesPage))).brightness, Brightness.dark);

    tester.platformDispatcher.platformBrightnessTestValue = Brightness.light;
    await tester.pumpAndSettle(); // The theme change is animated
    expect(Theme.of(tester.element(find.byType(DevicesPage))).brightness, Brightness.light);

    await unmountApp(tester);
  });
}
