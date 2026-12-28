import 'dart:async';
import 'dart:convert';

import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/core/device_repository.dart';
import 'package:hearth_app/core/group_repository.dart';
import 'package:hearth_app/core/hearth_client.dart';
import 'package:hearth_app/features/devices/devices_bloc.dart';
import 'package:hearth_app/features/devices/list/devices_page.dart';
import 'package:hearth_app/theme/hearth_theme.dart';
import 'package:hearth_app/widgets/section.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:material_ui/material_ui.dart';

/// Device name, type and connectivity, as the server sends them.
typedef Entry = ({String name, String type, String? connectivity});

const light = (name: 'Desk lamp', type: 'light', connectivity: null);
const sensor = (name: 'Hall sensor', type: 'motionSensor', connectivity: null);
const remote = (name: 'Bedside remote', type: 'remote', connectivity: null);
const lost = (name: 'Lost lamp', type: 'light', connectivity: 'disconnected');
const found = (name: 'Lost lamp', type: 'light', connectivity: 'connected');
const door = (name: 'Front door', type: 'contactSensor', connectivity: null);

String snapshotOf(List<Entry> entries) {
  final devices = [
    for (final (index, entry) in entries.indexed)
      {
        'id': 'device-$index',
        'integrationId': 'hue',
        'type': entry.type,
        'manufacturer': 'Signify',
        'modelId': 'LCA001',
        'productName': 'Hue product',
        'name': entry.name,
        'claimable': false,
        'properties': [
          if (entry.connectivity != null)
            {
              'name': 'connectivity',
              'propertyType': 'connectivity',
              'readonly': true,
              'kind': 'enum',
              'value': entry.connectivity,
              'allowedValues': ['connected', 'issues', 'disconnected', 'unknown'],
            },
        ],
      },
  ];
  return 'event: snapshot\ndata: ${jsonEncode({'devices': devices, 'integrations': <Object?>[]})}\n\n';
}

/// The server side of the device events connection.
class Connection {
  final _events = StreamController<String>();

  void send(String event) => _events.add(event);

  /// Runs outside fake async, as only there the client's event stream passes its end on.
  Future<void> drop(WidgetTester tester) async => tester.runAsync(_events.close);
}

/// Serves device events from [connection], and no groups.
DevicesBloc blocFor(Connection connection) {
  final client = HearthClient(
    baseUrl: Uri.parse('http://hearth.local:8080'),
    token: 'secret',
    client: MockClient.streaming((request, _) async {
      final body = request.url.path == '/api/groups'
          ? Stream.value(jsonEncode({'groups': <Object?>[]}))
          : connection._events.stream;
      return http.StreamedResponse(body.map(utf8.encode), 200);
    }),
  );
  return DevicesBloc(DeviceRepository(client), GroupRepository(client));
}

/// Starts the page and returns its connection to the server.
Future<Connection> pumpPage(WidgetTester tester) async {
  final connection = Connection();
  addTearDown(connection._events.close);
  await tester.pumpWidget(
    MaterialApp(
      theme: hearthTheme(Brightness.dark),
      home: BlocProvider(
        create: (_) => blocFor(connection)..add(const DevicesStarted()),
        child: const DevicesPage(),
      ),
    ),
  );
  return connection;
}

bool isSelected(WidgetTester tester, String label) => tester
    .widget<ChoiceChip>(
      find.ancestor(of: find.textContaining(label), matching: find.byType(ChoiceChip)).first,
    )
    .selected;

List<String> sectionTitles(WidgetTester tester) => [
  for (final section in tester.widgetList<Section>(find.byType(Section))) section.title,
];

Future<void> search(WidgetTester tester, String text) async {
  await tester.enterText(find.byType(TextField), text);
  await tester.pump();
}

// Removing the page closes the bloc, which cancels the connection and its idle timer. This has to
// happen in the test body, as pending timers are verified before teardowns run.
Future<void> unmountPage(WidgetTester tester) async {
  await tester.pumpWidget(const SizedBox());
  await tester.pump();
}

void main() {
  testWidgets('shows a pill per present device type, with its count', (tester) async {
    final connection = await pumpPage(tester);
    connection.send(snapshotOf([light, light, sensor]));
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
    final connection = await pumpPage(tester);
    connection.send(snapshotOf([light, sensor, remote]));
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
    final connection = await pumpPage(tester);
    connection.send(snapshotOf([light, remote]));
    await tester.pump();
    await tester.pump();
    await tester.tap(find.textContaining('Remotes'));
    await tester.pump();
    expect(find.text('Desk lamp'), findsNothing);

    connection.send(snapshotOf([light]));
    await tester.pump();
    await tester.pump();

    expect(find.textContaining('Remotes'), findsNothing);
    expect(find.text('Desk lamp'), findsOneWidget);
    expect(isSelected(tester, 'All'), isTrue);

    await unmountPage(tester);
  });

  testWidgets('selects the type again when it comes back', (tester) async {
    final connection = await pumpPage(tester);
    connection.send(snapshotOf([light, remote]));
    await tester.pump();
    await tester.pump();
    await tester.tap(find.textContaining('Remotes'));
    await tester.pump();
    connection.send(snapshotOf([light]));
    await tester.pump();
    await tester.pump();

    connection.send(snapshotOf([light, remote]));
    await tester.pump();
    await tester.pump();

    expect(find.text('Desk lamp'), findsNothing);
    expect(find.text('Bedside remote'), findsOneWidget);
    expect(isSelected(tester, 'Remotes'), isTrue);

    await unmountPage(tester);
  });

  testWidgets('sections the sensors by type', (tester) async {
    final connection = await pumpPage(tester);
    connection.send(snapshotOf([door, light, sensor]));
    await tester.pump();
    await tester.pump();
    expect(sectionTitles(tester), ['Devices']);

    await tester.tap(find.textContaining('Sensors'));
    await tester.pump();

    expect(sectionTitles(tester), ['Motion sensors', 'Contact sensors']);
    expect(find.text('Desk lamp'), findsNothing);

    await unmountPage(tester);
  });

  testWidgets('keeps the devices and pills when the connection drops', (tester) async {
    final connection = await pumpPage(tester);
    connection.send(snapshotOf([light]));
    await tester.pump();
    await tester.pump();

    await connection.drop(tester);
    await tester.pump();
    await tester.pump();

    expect(find.text('1 device · reconnecting…', findRichText: true), findsOneWidget);
    expect(find.text('Desk lamp'), findsOneWidget);
    expect(find.text('Lights 1', findRichText: true), findsOneWidget);

    await unmountPage(tester);
    // Lets the retry delay of the closed bloc run out
    await tester.pump(const Duration(seconds: 3));
  });

  group('unreachable', () {
    Future<void> send(WidgetTester tester, Connection connection, List<Entry> entries) async {
      connection.send(snapshotOf(entries));
      await tester.pump();
      await tester.pump();
    }

    testWidgets('has no pill while every device is reachable', (tester) async {
      final connection = await pumpPage(tester);
      await send(tester, connection, [light, found]);

      expect(find.textContaining('unreachable'), findsNothing);

      await unmountPage(tester);
    });

    testWidgets('shows only the unreachable devices until tapped again', (tester) async {
      final connection = await pumpPage(tester);
      await send(tester, connection, [light, lost, sensor]);

      await tester.tap(find.text('1 unreachable'));
      await tester.pump();
      expect(find.text('Lost lamp'), findsOneWidget);
      expect(find.text('Desk lamp'), findsNothing);
      expect(find.text('All 1', findRichText: true), findsOneWidget);

      await tester.tap(find.text('1 unreachable'));
      await tester.pump();
      expect(find.text('Desk lamp'), findsOneWidget);
      expect(find.text('Hall sensor'), findsOneWidget);

      await unmountPage(tester);
    });

    testWidgets('combines with the search', (tester) async {
      final connection = await pumpPage(tester);
      await send(tester, connection, [
        light,
        lost,
        (name: 'Lost sensor', type: 'motionSensor', connectivity: 'disconnected'),
      ]);

      await tester.tap(find.text('2 unreachable'));
      await search(tester, 'sensor');

      expect(find.text('Lost sensor'), findsOneWidget);
      expect(find.text('Lost lamp'), findsNothing);

      await unmountPage(tester);
    });

    testWidgets('lets go when the last unreachable device returns, for good', (tester) async {
      final connection = await pumpPage(tester);
      await send(tester, connection, [light, lost, sensor]);
      await tester.tap(find.text('1 unreachable'));
      await tester.pump();

      await send(tester, connection, [light, found, sensor]);
      expect(find.text('Desk lamp'), findsOneWidget);
      expect(find.textContaining('unreachable'), findsNothing);

      await send(tester, connection, [light, lost, sensor]);
      expect(find.text('Desk lamp'), findsOneWidget);

      await unmountPage(tester);
    });

    testWidgets('does not move the search field when the pill appears or is toggled', (
      tester,
    ) async {
      final connection = await pumpPage(tester);
      await send(tester, connection, [light, found]);
      final top = tester.getTopLeft(find.byType(TextField)).dy;

      await send(tester, connection, [light, lost]);
      expect(find.text('1 unreachable'), findsOneWidget);
      expect(tester.getTopLeft(find.byType(TextField)).dy, top);

      await tester.tap(find.text('1 unreachable'));
      await tester.pump();
      expect(tester.getTopLeft(find.byType(TextField)).dy, top);

      await unmountPage(tester);
    });

    testWidgets('keeps the pill while reconnecting, as the filter stays applied', (tester) async {
      final connection = await pumpPage(tester);
      await send(tester, connection, [light, lost]);
      await tester.tap(find.text('1 unreachable'));
      await tester.pump();

      await connection.drop(tester);
      await tester.pump();
      await tester.pump();

      expect(find.textContaining('reconnecting…', findRichText: true), findsOneWidget);
      expect(find.text('1 unreachable'), findsOneWidget);
      expect(find.text('Desk lamp'), findsNothing);
      // The pill is its own shape, so a dot after it could dangle at a wrapped line end
      expect(find.textContaining('·', findRichText: true), findsNothing);

      await unmountPage(tester);
      await tester.pump(const Duration(seconds: 3));
    });
  });

  group('without devices', () {
    testWidgets('shows placeholders while connecting', (tester) async {
      await pumpPage(tester);
      await tester.pump();

      expect(find.text('Connecting…', findRichText: true), findsOneWidget);
      expect(find.byType(Card), findsOneWidget);
      expect(find.byType(Section), findsNothing);
      expect(find.byType(ChoiceChip), findsNothing);
      expect(find.text('No devices yet'), findsNothing);

      await unmountPage(tester);
    });

    testWidgets('says so, without pills, when the server has no devices', (tester) async {
      final connection = await pumpPage(tester);
      connection.send(snapshotOf([]));
      await tester.pump();
      await tester.pump();

      expect(find.text('No devices yet'), findsOneWidget);
      expect(find.byType(ChoiceChip), findsNothing);

      await unmountPage(tester);
    });

    testWidgets('keeps the placeholders when the first connection drops', (tester) async {
      final connection = await pumpPage(tester);
      await connection.drop(tester);
      await tester.pump();
      await tester.pump();

      expect(find.text('Connecting…', findRichText: true), findsOneWidget);
      expect(find.byType(Card), findsOneWidget);
      expect(find.text('No devices yet'), findsNothing);

      await unmountPage(tester);
      // Lets the retry delay of the closed bloc run out
      await tester.pump(const Duration(seconds: 3));
    });

    testWidgets('shows the pills once devices arrive', (tester) async {
      final connection = await pumpPage(tester);
      connection.send(snapshotOf([]));
      await tester.pump();
      await tester.pump();

      connection.send(snapshotOf([light]));
      await tester.pump();
      await tester.pump();

      expect(find.text('No devices yet'), findsNothing);
      expect(find.text('Desk lamp'), findsOneWidget);
      expect(find.text('Lights 1', findRichText: true), findsOneWidget);

      await unmountPage(tester);
    });
  });

  group('search', () {
    testWidgets('shows only the devices whose name matches', (tester) async {
      final connection = await pumpPage(tester);
      connection.send(snapshotOf([light, sensor, door]));
      await tester.pump();
      await tester.pump();

      await search(tester, 'door');

      expect(find.text('Front door'), findsOneWidget);
      expect(find.text('Desk lamp'), findsNothing);
      expect(find.text('Hall sensor'), findsNothing);

      await unmountPage(tester);
    });

    testWidgets('counts the matches on the pills, hiding pills without matches', (tester) async {
      final connection = await pumpPage(tester);
      connection.send(snapshotOf([light, sensor, door]));
      await tester.pump();
      await tester.pump();

      await search(tester, 'o');

      expect(find.text('All 2', findRichText: true), findsOneWidget);
      expect(find.text('Sensors 2', findRichText: true), findsOneWidget);
      expect(find.textContaining('Lights'), findsNothing);

      await unmountPage(tester);
    });

    testWidgets('shows the matches of other types when the selected type has none', (tester) async {
      final connection = await pumpPage(tester);
      connection.send(snapshotOf([light, sensor]));
      await tester.pump();
      await tester.pump();
      await tester.tap(find.textContaining('Lights'));
      await tester.pump();

      await search(tester, 'sen');

      expect(find.text('Hall sensor'), findsOneWidget);
      expect(find.text('Desk lamp'), findsNothing);
      expect(find.textContaining('No matches'), findsNothing);
      expect(isSelected(tester, 'All'), isTrue);

      await unmountPage(tester);
    });

    testWidgets('selects the type again when the search is cleared', (tester) async {
      final connection = await pumpPage(tester);
      connection.send(snapshotOf([light, sensor]));
      await tester.pump();
      await tester.pump();
      await tester.tap(find.textContaining('Lights'));
      await tester.pump();
      await search(tester, 'sen');

      await search(tester, '');

      expect(find.text('Desk lamp'), findsOneWidget);
      expect(find.text('Hall sensor'), findsNothing);
      expect(isSelected(tester, 'Lights'), isTrue);

      await unmountPage(tester);
    });

    testWidgets('says so when nothing matches', (tester) async {
      final connection = await pumpPage(tester);
      connection.send(snapshotOf([light, sensor]));
      await tester.pump();
      await tester.pump();

      await search(tester, ' kitchen ');

      expect(find.text('No matches for "kitchen"'), findsOneWidget);
      expect(find.byType(Section), findsNothing);
      expect(find.text('All 0', findRichText: true), findsOneWidget);
      expect(find.byType(TextField), findsOneWidget);

      await unmountPage(tester);
    });

    testWidgets('clears the field and shows the devices again on clear search', (tester) async {
      final connection = await pumpPage(tester);
      connection.send(snapshotOf([light, sensor]));
      await tester.pump();
      await tester.pump();
      await search(tester, 'kitchen');

      await tester.tap(find.text('Clear search'));
      await tester.pump();

      expect(tester.widget<TextField>(find.byType(TextField)).controller?.text, isEmpty);
      expect(find.textContaining('No matches'), findsNothing);
      expect(find.text('Desk lamp'), findsOneWidget);
      expect(find.text('Hall sensor'), findsOneWidget);

      await unmountPage(tester);
    });

    testWidgets('shows the clear button in the field only while it has text', (tester) async {
      final connection = await pumpPage(tester);
      connection.send(snapshotOf([light, sensor]));
      await tester.pump();
      await tester.pump();
      expect(find.byTooltip('Clear search'), findsNothing);

      await search(tester, 'desk');
      expect(find.byTooltip('Clear search'), findsOneWidget);

      await search(tester, '');
      expect(find.byTooltip('Clear search'), findsNothing);

      await unmountPage(tester);
    });

    testWidgets('clears the search with the button in the field', (tester) async {
      final connection = await pumpPage(tester);
      connection.send(snapshotOf([light, sensor]));
      await tester.pump();
      await tester.pump();
      await search(tester, 'desk');
      expect(find.text('Hall sensor'), findsNothing);

      await tester.tap(find.byTooltip('Clear search'));
      await tester.pump();

      expect(tester.widget<TextField>(find.byType(TextField)).controller?.text, isEmpty);
      expect(find.byTooltip('Clear search'), findsNothing);
      expect(find.text('Desk lamp'), findsOneWidget);
      expect(find.text('Hall sensor'), findsOneWidget);

      await unmountPage(tester);
    });

    testWidgets('keeps the focus in the field when clearing with the button', (tester) async {
      final connection = await pumpPage(tester);
      connection.send(snapshotOf([light, sensor]));
      await tester.pump();
      await tester.pump();
      await tester.tap(find.byType(TextField));
      await search(tester, 'desk');
      final field = tester.state<EditableTextState>(find.byType(EditableText));
      expect(field.widget.focusNode.hasFocus, isTrue);

      await tester.tap(find.byTooltip('Clear search'));
      await tester.pump();

      expect(field.widget.focusNode.hasFocus, isTrue);

      await unmountPage(tester);
    });

    testWidgets('keeps the search in the field when the devices return', (tester) async {
      final connection = await pumpPage(tester);
      connection.send(snapshotOf([light, sensor]));
      await tester.pump();
      await tester.pump();
      await search(tester, 'desk');

      connection.send(snapshotOf([]));
      await tester.pump();
      await tester.pump();
      connection.send(snapshotOf([light, sensor]));
      await tester.pump();
      await tester.pump();

      expect(tester.widget<TextField>(find.byType(TextField)).controller?.text, 'desk');
      expect(find.text('Desk lamp'), findsOneWidget);
      expect(find.text('Hall sensor'), findsNothing);

      await unmountPage(tester);
    });
  });
}
