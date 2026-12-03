import 'dart:convert';

import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/core/device_repository.dart';
import 'package:hearth_app/core/hearth_client.dart';
import 'package:hearth_app/features/devices/devices_bloc.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';

String snapshotOf(Iterable<String> ids) {
  final devices = [
    for (final id in ids)
      {
        'id': id,
        'type': 'light',
        'manufacturer': 'Signify',
        'modelId': 'LCA001',
        'productName': 'Hue color lamp',
        'name': 'Light $id',
        'claimable': true,
        'properties': <Object?>[],
      },
  ];
  return 'event: snapshot\ndata: ${jsonEncode({'devices': devices})}\n\n';
}

/// Serves one response per connection attempt: a body to stream, or a status to fail with.
typedef Connection = ({Stream<String>? body, int status});

Connection serving(Stream<String> body) => (body: body, status: 200);

const Connection unavailable = (body: null, status: 503);

/// A live connection that never sends anything, for attempts beyond the ones a test scripts.
final Connection quiet = (body: Stream<String>.multi((_) {}), status: 200);

DevicesBloc blocFor(
  List<Connection> connections, {
  Duration retryDelay = const Duration(milliseconds: 10),
}) {
  final remaining = [...connections];
  final client = HearthClient(
    baseUrl: Uri.parse('http://hearth.local:8080'),
    token: 'secret',
    client: MockClient.streaming((_, _) async {
      final connection = remaining.isEmpty ? quiet : remaining.removeAt(0);
      return http.StreamedResponse(
        (connection.body ?? const Stream<String>.empty()).map(utf8.encode),
        connection.status,
      );
    }),
  );
  return DevicesBloc(DeviceRepository(client), retryDelay: retryDelay);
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

  test('closes without waiting for the retry delay', () async {
    final bloc = blocFor([unavailable], retryDelay: const Duration(hours: 1));

    final reconnecting = bloc.stream.firstWhere(
      (state) => state.status == ConnectionStatus.reconnecting,
    );
    bloc.add(const DevicesStarted());
    await reconnecting;

    await bloc.close().timeout(const Duration(seconds: 1));
    expect(bloc.isClosed, isTrue);
  });
}
