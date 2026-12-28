import 'dart:async';
import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/core/device_repository.dart';
import 'package:hearth_app/core/event_log_repository.dart';
import 'package:hearth_app/core/group_repository.dart';
import 'package:hearth_app/core/hearth_client.dart';
import 'package:hearth_app/features/devices/list/devices_page.dart';
import 'package:hearth_app/main.dart';
import 'package:hearth_app/router.dart';
import 'package:hearth_app/widgets/section.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:material_ui/material_ui.dart';

/// Serves one snapshot with a device per given connectivity, then stays connected silently.
/// The devices are named `Light <index>` with id `device-<index>`; [groups] maps a group name to
/// the ids of its devices.
HearthClient clientWith(
  List<String> connectivities, {
  String type = 'light',
  Map<String, List<String>> groups = const {},
}) {
  final devices = [
    for (final (index, connectivity) in connectivities.indexed)
      {
        'id': 'device-$index',
        'integrationId': 'hue',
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
  final snapshot =
      'event: snapshot\ndata: ${jsonEncode({'devices': devices, 'integrations': <Object?>[]})}\n\n';
  final groupList = jsonEncode({
    'groups': [
      for (final MapEntry(key: name, value: deviceIds) in groups.entries)
        {'id': name, 'name': name, 'deviceIds': deviceIds, 'revision': 1, 'owner': 'hearth'},
    ],
  });

  return HearthClient(
    baseUrl: Uri.parse('http://hearth.local:8080'),
    token: 'secret',
    client: MockClient.streaming((request, _) async {
      if (request.url.path == '/api/groups') {
        return http.StreamedResponse(Stream.value(utf8.encode(groupList)), 200);
      }
      final body = Stream<List<int>>.multi((controller) => controller.add(utf8.encode(snapshot)));
      return http.StreamedResponse(body, 200);
    }),
  );
}

Future<void> pumpApp(WidgetTester tester, HearthClient client) => tester.pumpWidget(
  App(
    deviceRepository: DeviceRepository(client),
    eventLogRepository: EventLogRepository(client),
    groupRepository: GroupRepository(client),
    router: createRouter(),
  ),
);

/// The section titles in the order they appear on the page.
List<String> sectionTitles(WidgetTester tester) => [
  for (final section in tester.widgetList<Section>(find.byType(Section))) section.title,
];

// Removing the app closes the bloc, which cancels the connection and its idle timer. This has to
// happen in the test body, as pending timers are verified before teardowns run.
Future<void> unmountApp(WidgetTester tester) async {
  await tester.pumpWidget(const SizedBox());
  await tester.pump();
}

void main() {
  testWidgets('shows the devices page with its title', (tester) async {
    await pumpApp(tester, clientWith([]));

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
    await pumpApp(tester, clientWith(['connected', 'connected']));
    await tester.pump();

    expect(find.text('2 devices'), findsOneWidget);

    await unmountApp(tester);
  });

  testWidgets('shows how many devices are unreachable', (tester) async {
    await pumpApp(tester, clientWith(['connected', 'disconnected', 'issues']));
    await tester.pump();

    expect(find.textContaining('3 devices'), findsOneWidget);
    expect(find.textContaining('1 unreachable'), findsOneWidget);

    await unmountApp(tester);
  });

  testWidgets('lists a device of an unknown type by its product name', (tester) async {
    await pumpApp(tester, clientWith(['connected'], type: 'toaster'));
    await tester.pump();

    expect(find.text('Light 0'), findsOneWidget);
    expect(find.text('Hue color lamp'), findsOneWidget);

    await unmountApp(tester);
  });

  testWidgets('lists all devices under Devices without groups', (tester) async {
    await pumpApp(tester, clientWith(['connected', 'connected']));
    await tester.pump();

    expect(sectionTitles(tester), ['Devices']);
    expect(find.text('Light 0'), findsOneWidget);
    expect(find.text('Light 1'), findsOneWidget);

    await unmountApp(tester);
  });

  testWidgets('shows a section per group, then the ungrouped devices', (tester) async {
    await pumpApp(
      tester,
      clientWith(
        ['connected', 'connected', 'connected'],
        groups: {
          'Kitchen': ['device-1'],
          'Bedroom': ['device-0', 'device-1'],
        },
      ),
    );
    await tester.pump();

    expect(sectionTitles(tester), ['Kitchen', 'Bedroom', 'Other']);
    expect(find.text('Light 1'), findsNWidgets(2));
    final other = find.ancestor(of: find.text('Light 2'), matching: find.byType(Section));
    expect(tester.widget<Section>(other).title, 'Other');

    await unmountApp(tester);
  });

  testWidgets('follows the system brightness', (tester) async {
    addTearDown(tester.platformDispatcher.clearPlatformBrightnessTestValue);

    tester.platformDispatcher.platformBrightnessTestValue = Brightness.dark;
    await pumpApp(tester, clientWith([]));
    expect(Theme.of(tester.element(find.byType(DevicesPage))).brightness, Brightness.dark);

    tester.platformDispatcher.platformBrightnessTestValue = Brightness.light;
    await tester.pumpAndSettle(); // The theme change is animated
    expect(Theme.of(tester.element(find.byType(DevicesPage))).brightness, Brightness.light);

    await unmountApp(tester);
  });
}
