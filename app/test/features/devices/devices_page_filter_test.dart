import 'dart:async';
import 'dart:convert';

import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/core/device_repository.dart';
import 'package:hearth_app/core/group_repository.dart';
import 'package:hearth_app/core/hearth_client.dart';
import 'package:hearth_app/features/devices/devices_bloc.dart';
import 'package:hearth_app/features/devices/devices_page.dart';
import 'package:hearth_app/theme/hearth_theme.dart';
import 'package:hearth_app/widgets/section.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:material_ui/material_ui.dart';

/// Device name and type, as the server sends them.
typedef Entry = ({String name, String type});

const light = (name: 'Desk lamp', type: 'light');
const sensor = (name: 'Hall sensor', type: 'motionSensor');
const remote = (name: 'Bedside remote', type: 'remote');
const door = (name: 'Front door', type: 'contactSensor');

String snapshotOf(List<Entry> entries) {
  final devices = [
    for (final (index, entry) in entries.indexed)
      {
        'id': 'device-$index',
        'type': entry.type,
        'manufacturer': 'Signify',
        'modelId': 'LCA001',
        'productName': 'Hue product',
        'name': entry.name,
        'claimable': false,
        'properties': <Object?>[],
      },
  ];
  return 'event: snapshot\ndata: ${jsonEncode({'devices': devices})}\n\n';
}

/// Serves device events from [events], and no groups.
DevicesBloc blocFor(StreamController<String> events) {
  final client = HearthClient(
    baseUrl: Uri.parse('http://hearth.local:8080'),
    token: 'secret',
    client: MockClient.streaming((request, _) async {
      final body = request.url.path == '/api/groups'
          ? Stream.value(jsonEncode({'groups': <Object?>[]}))
          : events.stream;
      return http.StreamedResponse(body.map(utf8.encode), 200);
    }),
  );
  return DevicesBloc(DeviceRepository(client), GroupRepository(client));
}

/// Starts the page and returns a function to send it device events.
Future<void Function(String)> pumpPage(WidgetTester tester) async {
  final events = StreamController<String>();
  addTearDown(events.close);
  await tester.pumpWidget(
    MaterialApp(
      theme: hearthTheme(Brightness.dark),
      home: BlocProvider(
        create: (_) => blocFor(events)..add(const DevicesStarted()),
        child: const DevicesPage(),
      ),
    ),
  );
  return events.add;
}

bool isSelected(WidgetTester tester, String label) => tester
    .widget<ChoiceChip>(
      find.ancestor(of: find.textContaining(label), matching: find.byType(ChoiceChip)).first,
    )
    .selected;

List<String> sectionTitles(WidgetTester tester) => [
  for (final section in tester.widgetList<Section>(find.byType(Section))) section.title,
];

// Removing the page closes the bloc, which cancels the connection and its idle timer. This has to
// happen in the test body, as pending timers are verified before teardowns run.
Future<void> unmountPage(WidgetTester tester) async {
  await tester.pumpWidget(const SizedBox());
  await tester.pump();
}

void main() {
  testWidgets('shows a pill per present device type, with its count', (tester) async {
    final send = await pumpPage(tester);
    send(snapshotOf([light, light, sensor]));
    await tester.pump();
    await tester.pump();

    expect(find.textContaining('All'), findsOneWidget);
    expect(find.textContaining('Lights'), findsOneWidget);
    expect(find.textContaining('Sensors'), findsOneWidget);
    expect(find.textContaining('Remotes'), findsNothing);
    expect(find.textContaining('Unknown'), findsNothing);
    expect(find.text('All 3', findRichText: true), findsOneWidget);
    expect(find.text('Lights 2', findRichText: true), findsOneWidget);

    await unmountPage(tester);
  });

  testWidgets('shows only the devices of the tapped pill', (tester) async {
    final send = await pumpPage(tester);
    send(snapshotOf([light, sensor, remote]));
    await tester.pump();
    await tester.pump();
    expect(find.text('Desk lamp'), findsOneWidget);
    expect(find.text('Hall sensor'), findsOneWidget);

    await tester.tap(find.textContaining('Lights'));
    await tester.pump();

    expect(find.text('Desk lamp'), findsOneWidget);
    expect(find.text('Hall sensor'), findsNothing);
    expect(find.text('Bedside remote'), findsNothing);
    expect(isSelected(tester, 'Lights'), isTrue);

    await tester.tap(find.textContaining('All'));
    await tester.pump();

    expect(find.text('Hall sensor'), findsOneWidget);

    await unmountPage(tester);
  });

  testWidgets('falls back to all when the selected type disappears', (tester) async {
    final send = await pumpPage(tester);
    send(snapshotOf([light, remote]));
    await tester.pump();
    await tester.pump();
    await tester.tap(find.textContaining('Remotes'));
    await tester.pump();
    expect(find.text('Desk lamp'), findsNothing);

    send(snapshotOf([light]));
    await tester.pump();
    await tester.pump();

    expect(find.textContaining('Remotes'), findsNothing);
    expect(find.text('Desk lamp'), findsOneWidget);
    expect(isSelected(tester, 'All'), isTrue);

    await unmountPage(tester);
  });

  testWidgets('selects the type again when it comes back', (tester) async {
    final send = await pumpPage(tester);
    send(snapshotOf([light, remote]));
    await tester.pump();
    await tester.pump();
    await tester.tap(find.textContaining('Remotes'));
    await tester.pump();
    send(snapshotOf([light]));
    await tester.pump();
    await tester.pump();

    send(snapshotOf([light, remote]));
    await tester.pump();
    await tester.pump();

    expect(find.text('Desk lamp'), findsNothing);
    expect(find.text('Bedside remote'), findsOneWidget);
    expect(isSelected(tester, 'Remotes'), isTrue);

    await unmountPage(tester);
  });

  testWidgets('sections the sensors by type', (tester) async {
    final send = await pumpPage(tester);
    send(snapshotOf([door, light, sensor]));
    await tester.pump();
    await tester.pump();
    expect(sectionTitles(tester), ['Devices']);

    await tester.tap(find.textContaining('Sensors'));
    await tester.pump();

    expect(sectionTitles(tester), ['Motion sensors', 'Contact sensors']);
    expect(find.text('Desk lamp'), findsNothing);

    await unmountPage(tester);
  });
}
