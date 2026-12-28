import 'dart:async';
import 'dart:convert';

import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/core/device_repository.dart';
import 'package:hearth_app/core/group_repository.dart';
import 'package:hearth_app/core/hearth_client.dart';
import 'package:hearth_app/features/devices/devices_bloc.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';

/// A snapshot with a Hue device per id, and the Hue integration with a gateway per gateway id.
String snapshotOf(Iterable<String> ids, {Iterable<String> gatewayIds = const []}) {
  final devices = [
    for (final id in ids)
      {
        'id': id,
        'integrationId': 'hue',
        'type': 'light',
        'manufacturer': 'Signify',
        'modelId': 'LCA001',
        'productName': 'Hue color lamp',
        'name': 'Light $id',
        'claimable': true,
        'properties': <Object?>[],
      },
  ];
  final integrations = [
    {
      'id': 'hue',
      'name': 'Hue',
      'gateways': [
        for (final id in gatewayIds)
          {
            'id': id,
            'name': 'Gateway $id',
            'manufacturer': 'Signify',
            'modelId': 'BSB002',
            'productName': 'Hue Bridge',
          },
      ],
    },
  ];
  return 'event: snapshot\ndata: ${jsonEncode({'devices': devices, 'integrations': integrations})}\n\n';
}

/// Serves one response per connection attempt: a body to stream, or a status to fail with.
typedef Connection = ({Stream<String>? body, int status});

Connection serving(Stream<String> body) => (body: body, status: 200);

const Connection unavailable = (body: null, status: 503);

/// A live connection that never sends anything, for attempts beyond the ones a test scripts.
final Connection quiet = (body: Stream<String>.multi((_) {}), status: 200);

/// Group names with the ids of their devices, as the server lists them.
String groupsOf(Map<String, List<String>> groups) => jsonEncode({
  'groups': [
    for (final MapEntry(key: name, value: deviceIds) in groups.entries)
      {'id': name, 'name': name, 'deviceIds': deviceIds, 'revision': 1, 'owner': 'hearth'},
  ],
});

Connection get noGroups => serving(Stream.value(groupsOf({})));

/// Serves the scripted [connections] to the device events, and [groupFetches] to the groups.
DevicesBloc blocFor(
  List<Connection> connections, {
  List<Connection> groupFetches = const [],
  List<String>? requestedPaths,
  Duration retryDelay = const Duration(milliseconds: 10),
}) {
  final remainingConnections = [...connections];
  final remainingGroupFetches = [...groupFetches];
  final client = HearthClient(
    baseUrl: Uri.parse('http://hearth.local:8080'),
    token: 'secret',
    client: MockClient.streaming((request, _) async {
      requestedPaths?.add(request.url.path);
      final connection = request.url.path == '/api/groups'
          ? (remainingGroupFetches.isEmpty ? noGroups : remainingGroupFetches.removeAt(0))
          : (remainingConnections.isEmpty ? quiet : remainingConnections.removeAt(0));
      return http.StreamedResponse(
        (connection.body ?? const Stream<String>.empty()).map(utf8.encode),
        connection.status,
      );
    }),
  );
  return DevicesBloc(DeviceRepository(client), GroupRepository(client), retryDelay: retryDelay);
}

class ErrorRecorder extends BlocObserver {
  final errors = <Object>[];

  @override
  void onError(BlocBase<dynamic> bloc, Object error, StackTrace stackTrace) {
    errors.add(error);
    super.onError(bloc, error, stackTrace);
  }
}

class _NoObserver extends BlocObserver {
  const _NoObserver();
}

Matcher state(ConnectionStatus status, List<String> deviceIds) => isA<DevicesState>()
    .having((state) => state.status, 'status', status)
    .having((state) => state.devices.keys.toList(), 'device ids', deviceIds);

Matcher withGateways(ConnectionStatus status, List<String> gatewayIds) => isA<DevicesState>()
    .having((state) => state.status, 'status', status)
    .having(
      (state) => state.integrations['hue']?.gateways.map((gateway) => gateway.id).toList(),
      'gateway ids',
      gatewayIds,
    );

Matcher withGroups(ConnectionStatus status, List<String> groupNames) => isA<DevicesState>()
    .having((state) => state.status, 'status', status)
    .having((state) => state.groups.map((group) => group.name).toList(), 'groups', groupNames);

void main() {
  test('starts connecting without devices', () async {
    final bloc = blocFor([]);
    addTearDown(bloc.close);

    expect(bloc.state, state(ConnectionStatus.connecting, []));
  });

  test('goes live with the devices of the snapshot', () async {
    final bloc = blocFor([
      serving(Stream.value(snapshotOf(['a', 'b']))),
    ]);
    addTearDown(bloc.close);

    final states = expectLater(bloc.stream, emits(state(ConnectionStatus.live, ['a', 'b'])));
    bloc.add(const DevicesStarted());

    await states;
  });

  test(
    'keeps the last devices while reconnecting, then replaces them with the new snapshot',
    () async {
      final bloc = blocFor([
        serving(Stream.value(snapshotOf(['a']))),
        serving(Stream.value(snapshotOf(['b']))),
      ]);
      addTearDown(bloc.close);

      // The stream ending after the snapshot counts as a dropped connection
      final states = expectLater(
        bloc.stream,
        emitsInOrder([
          state(ConnectionStatus.live, ['a']),
          state(ConnectionStatus.reconnecting, ['a']),
          state(ConnectionStatus.live, ['b']),
        ]),
      );
      bloc.add(const DevicesStarted());

      await states;
    },
  );

  test(
    'keeps the last integrations while reconnecting, then replaces them with the new snapshot',
    () async {
      final bloc = blocFor([
        serving(Stream.value(snapshotOf(['a'], gatewayIds: ['bridge-1']))),
        serving(Stream.value(snapshotOf(['a'], gatewayIds: ['bridge-2']))),
      ]);
      addTearDown(bloc.close);

      final states = expectLater(
        bloc.stream,
        emitsInOrder([
          withGateways(ConnectionStatus.live, ['bridge-1']),
          withGateways(ConnectionStatus.reconnecting, ['bridge-1']),
          withGateways(ConnectionStatus.live, ['bridge-2']),
        ]),
      );
      bloc.add(const DevicesStarted());

      await states;
      expect(bloc.state.deviceIntegration('a')?.name, 'Hue');
    },
  );

  test('reports a failed connection, then keeps retrying', () async {
    // A bloc picks up the observer when it is created
    final observer = ErrorRecorder();
    Bloc.observer = observer;
    addTearDown(() => Bloc.observer = const _NoObserver());
    final bloc = blocFor([
      unavailable,
      serving(Stream.value(snapshotOf(['a']))),
    ]);
    addTearDown(bloc.close);

    final states = expectLater(
      bloc.stream,
      emitsInOrder([
        state(ConnectionStatus.reconnecting, []),
        state(ConnectionStatus.live, ['a']),
      ]),
    );
    bloc.add(const DevicesStarted());

    await states;
    expect(observer.errors, [isA<HearthClientException>()]);
  });

  test('closes without waiting for the retry delay, and without reconnecting', () async {
    final requestedPaths = <String>[];
    final bloc = blocFor(
      [unavailable],
      requestedPaths: requestedPaths,
      retryDelay: const Duration(hours: 1),
    );

    final reconnecting = bloc.stream.firstWhere(
      (state) => state.status == ConnectionStatus.reconnecting,
    );
    bloc.add(const DevicesStarted());
    await reconnecting;
    final requestsBeforeClose = requestedPaths.length;

    await bloc.close().timeout(const Duration(seconds: 1));
    expect(bloc.isClosed, isTrue);
    expect(requestedPaths, hasLength(requestsBeforeClose));
  });

  group('groups', () {
    test('goes live with the groups', () async {
      final bloc = blocFor(
        [
          serving(Stream.value(snapshotOf(['a', 'b']))),
        ],
        groupFetches: [
          serving(
            Stream.value(
              groupsOf({
                'Kitchen': ['a'],
                'Bedroom': ['b'],
              }),
            ),
          ),
        ],
      );
      addTearDown(bloc.close);

      final states = expectLater(
        bloc.stream,
        emits(withGroups(ConnectionStatus.live, ['Kitchen', 'Bedroom'])),
      );
      bloc.add(const DevicesStarted());

      await states;
      expect(bloc.state.groups.first.deviceIds, {'a'});
    });

    test('goes live without groups when they fail to load, and reports it', () async {
      final observer = ErrorRecorder();
      Bloc.observer = observer;
      addTearDown(() => Bloc.observer = const _NoObserver());
      final bloc = blocFor(
        [
          serving(Stream.value(snapshotOf(['a']))),
        ],
        groupFetches: [unavailable],
      );
      addTearDown(bloc.close);

      final states = expectLater(
        bloc.stream,
        emits(allOf(state(ConnectionStatus.live, ['a']), withGroups(ConnectionStatus.live, []))),
      );
      bloc.add(const DevicesStarted());

      await states;
      expect(observer.errors, [isA<HearthClientException>()]);
    });

    test('keeps the groups while reconnecting, then reloads them', () async {
      final bloc = blocFor(
        [
          serving(Stream.value(snapshotOf(['a']))),
          serving(Stream.value(snapshotOf(['a']))),
        ],
        groupFetches: [
          serving(
            Stream.value(
              groupsOf({
                'Kitchen': ['a'],
              }),
            ),
          ),
          serving(
            Stream.value(
              groupsOf({
                'Pantry': ['a'],
              }),
            ),
          ),
        ],
      );
      addTearDown(bloc.close);

      final states = expectLater(
        bloc.stream,
        emitsInOrder([
          withGroups(ConnectionStatus.live, ['Kitchen']),
          withGroups(ConnectionStatus.reconnecting, ['Kitchen']),
          withGroups(ConnectionStatus.live, ['Pantry']),
        ]),
      );
      bloc.add(const DevicesStarted());

      await states;
    });

    test('does not connect when closed while loading the groups', () async {
      final groups = StreamController<String>();
      final requestedPaths = <String>[];
      final bloc = blocFor(
        [],
        groupFetches: [serving(groups.stream)],
        requestedPaths: requestedPaths,
      );
      bloc.add(const DevicesStarted());
      await pumpEventQueue();

      await bloc.close();
      groups.add(groupsOf({}));
      await groups.close();
      await pumpEventQueue();

      expect(requestedPaths, ['/api/groups']);
    });

    test('keeps the last groups when they fail to reload', () async {
      final bloc = blocFor(
        [
          serving(Stream.value(snapshotOf(['a']))),
          serving(Stream.value(snapshotOf(['a']))),
        ],
        groupFetches: [
          serving(
            Stream.value(
              groupsOf({
                'Kitchen': ['a'],
              }),
            ),
          ),
          unavailable,
        ],
      );
      addTearDown(bloc.close);

      final states = expectLater(
        bloc.stream,
        emitsInOrder([
          withGroups(ConnectionStatus.live, ['Kitchen']),
          withGroups(ConnectionStatus.reconnecting, ['Kitchen']),
          withGroups(ConnectionStatus.live, ['Kitchen']),
        ]),
      );
      bloc.add(const DevicesStarted());

      await states;
    });
  });
}
