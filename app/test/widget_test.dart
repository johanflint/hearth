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

/// Serves one snapshot with a device per given connectivity, then stays connected silently until
/// the returned stream controller is closed.
(DeviceRepository, StreamController<List<int>>) repositoryWith(List<String> connectivities) {
  final devices = [
    for (final (index, connectivity) in connectivities.indexed)
      {
        'id': 'device-$index',
        'type': 'light',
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

  // ignore: close_sinks, closed by unmountApp
  final body = StreamController<List<int>>()..add(utf8.encode(snapshot));
  final repository = DeviceRepository(
    HearthClient(
      baseUrl: Uri.parse('http://hearth.local:8080'),
      token: 'secret',
      client: MockClient.streaming((_, _) async => http.StreamedResponse(body.stream, 200)),
    ),
  );
  return (repository, body);
}

Future<void> pumpApp(WidgetTester tester, DeviceRepository repository) =>
    tester.pumpWidget(App(deviceRepository: repository));

// An idle connection is only released once its stream ends, so end it to leave no 45 s timer behind.
// This has to happen in the test body, as pending timers are verified before teardowns run.
Future<void> unmountApp(WidgetTester tester, StreamController<List<int>> connection) async {
  await tester.pumpWidget(const SizedBox());
  await connection.close();
  await tester.pump();
}

void main() {
  testWidgets('shows the devices page with its title', (tester) async {
    final (repository, connection) = repositoryWith([]);
    await pumpApp(tester, repository);

    expect(find.byType(DevicesPage), findsOneWidget);
    expect(find.text('Devices'), findsOneWidget);

    await unmountApp(tester, connection);
  });

  testWidgets('shows the device count once connected', (tester) async {
    final (repository, connection) = repositoryWith(['connected', 'connected']);
    await pumpApp(tester, repository);
    await tester.pump();

    expect(find.text('2 devices'), findsOneWidget);

    await unmountApp(tester, connection);
  });

  testWidgets('shows how many devices are unreachable', (tester) async {
    final (repository, connection) = repositoryWith(['connected', 'disconnected', 'issues']);
    await pumpApp(tester, repository);
    await tester.pump();

    expect(find.textContaining('3 devices'), findsOneWidget);
    expect(find.textContaining('1 unreachable'), findsOneWidget);

    await unmountApp(tester, connection);
  });

  testWidgets('follows the system brightness', (tester) async {
    addTearDown(tester.platformDispatcher.clearPlatformBrightnessTestValue);

    tester.platformDispatcher.platformBrightnessTestValue = Brightness.dark;
    final (repository, connection) = repositoryWith([]);
    await pumpApp(tester, repository);
    expect(Theme.of(tester.element(find.byType(DevicesPage))).brightness, Brightness.dark);

    tester.platformDispatcher.platformBrightnessTestValue = Brightness.light;
    await tester.pumpAndSettle(); // The theme change is animated
    expect(Theme.of(tester.element(find.byType(DevicesPage))).brightness, Brightness.light);

    await unmountApp(tester, connection);
  });
}
