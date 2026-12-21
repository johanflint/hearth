import 'dart:async';
import 'dart:convert';

import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/core/event_log_repository.dart';
import 'package:hearth_app/core/hearth_client.dart';
import 'package:hearth_app/features/devices/detail/device_events_bloc.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';

Map<String, Object?> logged(int id) => {
  'id': id,
  'at': '2026-12-07T21:00:00Z',
  'type': 'propertyChanged',
  'deviceId': 'light-1',
  'propertyId': 'on',
  'oldValue': {'kind': 'boolean', 'value': false},
  'newValue': {'kind': 'boolean', 'value': true},
  'initiatedBy': {'type': 'external'},
};

String page(List<int> ids, {int? nextBefore}) => jsonEncode({
  'events': [for (final id in ids) logged(id)],
  'nextBefore': nextBefore,
});

String streamed(int id) => 'id: $id\ndata: ${jsonEncode(logged(id))}\n\n';

/// Serves one response per request: a body to stream, or a status to fail with.
typedef Response = ({Stream<String>? body, int status});

Response serving(Stream<String> body) => (body: body, status: 200);

Response servingPage(List<int> ids, {int? nextBefore}) =>
    serving(Stream.value(page(ids, nextBefore: nextBefore)));

const Response unavailable = (body: null, status: 503);

/// A live connection that never sends anything, for attempts beyond the ones a test scripts.
final Response quiet = (body: Stream<String>.multi((_) {}), status: 200);

/// Serves the scripted [pages] to the event log, and [connections] to its stream.
DeviceEventsBloc blocFor({
  List<Response> pages = const [],
  List<Response> connections = const [],
  void Function(http.BaseRequest request)? onRequest,
  Duration retryDelay = const Duration(milliseconds: 10),
}) {
  final remainingPages = [...pages];
  final remainingConnections = [...connections];
  final client = HearthClient(
    baseUrl: Uri.parse('http://hearth.local:8080'),
    token: 'secret',
    client: MockClient.streaming((request, _) async {
      onRequest?.call(request);
      final response = request.url.path == '/api/eventlog/events'
          ? (remainingConnections.isEmpty ? quiet : remainingConnections.removeAt(0))
          : remainingPages.removeAt(0);
      return http.StreamedResponse(
        (response.body ?? const Stream<String>.empty()).map(utf8.encode),
        response.status,
      );
    }),
  );
  return DeviceEventsBloc(EventLogRepository(client), deviceId: 'light-1', retryDelay: retryDelay);
}

bool isStream(http.BaseRequest request) => request.url.path == '/api/eventlog/events';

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

ErrorRecorder recordErrors() {
  // A bloc picks up the observer when it is created
  final observer = ErrorRecorder();
  Bloc.observer = observer;
  addTearDown(() => Bloc.observer = const _NoObserver());
  return observer;
}

Matcher state(DeviceEventsStatus status, List<int> ids) => isA<DeviceEventsState>()
    .having((state) => state.status, 'status', status)
    .having((state) => state.events.map((event) => event.id).toList(), 'event ids', ids);

Matcher older(DeviceEventsStatus olderStatus, List<int> ids, {int? nextBefore}) =>
    isA<DeviceEventsState>()
        .having((state) => state.olderStatus, 'olderStatus', olderStatus)
        .having((state) => state.events.map((event) => event.id).toList(), 'event ids', ids)
        .having((state) => state.nextBefore, 'nextBefore', nextBefore);

Future<void> start(DeviceEventsBloc bloc) async {
  bloc.add(const DeviceEventsStarted());
  await bloc.stream.firstWhere((state) => state.status == DeviceEventsStatus.loaded);
}

void main() {
  group('DeviceEventsStarted', () {
    test("loads the device's latest page", () async {
      final requests = <http.BaseRequest>[];
      final bloc = blocFor(
        pages: [
          servingPage([3, 2], nextBefore: 2),
        ],
        onRequest: requests.add,
      );
      addTearDown(bloc.close);

      final states = expectLater(
        bloc.stream,
        emitsInOrder([
          state(DeviceEventsStatus.loading, []),
          state(DeviceEventsStatus.loaded, [3, 2]),
        ]),
      );
      bloc.add(const DeviceEventsStarted());

      await states;
      expect(bloc.state.nextBefore, 2);
      expect(requests.first.url.queryParameters, {'deviceId': 'light-1', 'limit': '50'});
    });

    test("reports a page that fails to load, and doesn't follow the log", () async {
      final observer = recordErrors();
      final requests = <http.BaseRequest>[];
      final bloc = blocFor(pages: [unavailable], onRequest: requests.add);
      addTearDown(bloc.close);

      final states = expectLater(
        bloc.stream,
        emitsInOrder([state(DeviceEventsStatus.loading, []), state(DeviceEventsStatus.failed, [])]),
      );
      bloc.add(const DeviceEventsStarted());

      await states;
      await pumpEventQueue();
      expect(observer.errors, [isA<HearthClientException>()]);
      expect(requests.where(isStream), isEmpty);
    });

    test('loads the page again when retried after a failure', () async {
      final bloc = blocFor(
        pages: [
          unavailable,
          servingPage([1]),
        ],
      );
      addTearDown(bloc.close);
      bloc.add(const DeviceEventsStarted());
      await bloc.stream.firstWhere((state) => state.status == DeviceEventsStatus.failed);

      final states = expectLater(
        bloc.stream,
        emitsInOrder([
          state(DeviceEventsStatus.loading, []),
          state(DeviceEventsStatus.loaded, [1]),
        ]),
      );
      bloc.add(const DeviceEventsStarted());

      await states;
    });

    test('puts live events on top, continuing after the newest event shown', () async {
      final requests = <http.BaseRequest>[];
      final bloc = blocFor(
        pages: [
          servingPage([2, 1]),
        ],
        connections: [
          serving(Stream.fromIterable([streamed(3), streamed(4)])),
        ],
        onRequest: requests.add,
      );
      addTearDown(bloc.close);

      final states = expectLater(
        bloc.stream,
        emitsThrough(state(DeviceEventsStatus.loaded, [4, 3, 2, 1])),
      );
      bloc.add(const DeviceEventsStarted());

      await states;
      expect(requests.firstWhere(isStream).headers['Last-Event-ID'], '2');
    });

    test('follows the log from the start when the device has no events yet', () async {
      final requests = <http.BaseRequest>[];
      final bloc = blocFor(pages: [servingPage([])], onRequest: requests.add);
      addTearDown(bloc.close);

      await start(bloc);
      await pumpEventQueue();

      expect(requests.firstWhere(isStream).headers['Last-Event-ID'], '0');
    });

    test('reconnects after the newest event, live ones included, and reports failures', () async {
      final observer = recordErrors();
      final lastEventIds = <String?>[];
      final thirdConnection = Completer<void>();
      final bloc = blocFor(
        pages: [
          servingPage([2, 1]),
        ],
        connections: [serving(Stream.value(streamed(3))), unavailable],
        onRequest: (request) {
          if (isStream(request)) {
            lastEventIds.add(request.headers['Last-Event-ID']);
            if (lastEventIds.length == 3) {
              thirdConnection.complete();
            }
          }
        },
      );
      addTearDown(bloc.close);

      bloc.add(const DeviceEventsStarted());
      await thirdConnection.future;

      expect(lastEventIds, ['2', '3', '3']);
      expect(bloc.state, state(DeviceEventsStatus.loaded, [3, 2, 1]));
      expect(observer.errors, [isA<HearthClientException>()]);
    });

    test('closes without waiting for the retry delay, and without reconnecting', () async {
      final streamRequests = <http.BaseRequest>[];
      final bloc = blocFor(
        pages: [
          servingPage([1]),
        ],
        connections: [unavailable],
        onRequest: (request) => isStream(request) ? streamRequests.add(request) : null,
        retryDelay: const Duration(hours: 1),
      );
      bloc.add(const DeviceEventsStarted());
      await pumpEventQueue();
      expect(streamRequests, hasLength(1));

      await bloc.close().timeout(const Duration(seconds: 1));
      expect(bloc.isClosed, isTrue);
      expect(streamRequests, hasLength(1));
    });

    test('ignores starting again unless it failed', () async {
      final requests = <http.BaseRequest>[];
      final bloc = blocFor(
        pages: [
          servingPage([1]),
        ],
        onRequest: requests.add,
      );
      addTearDown(bloc.close);

      bloc
        ..add(const DeviceEventsStarted())
        ..add(const DeviceEventsStarted());
      await bloc.stream.firstWhere((state) => state.status == DeviceEventsStatus.loaded);
      bloc.add(const DeviceEventsStarted());
      await pumpEventQueue();

      expect(requests.where((request) => !isStream(request)), hasLength(1));
      expect(requests.where(isStream), hasLength(1));
    });
  });

  group('OlderDeviceEventsRequested', () {
    test('adds the older page below and moves the cursor', () async {
      final requests = <http.BaseRequest>[];
      final bloc = blocFor(
        pages: [
          servingPage([3, 2], nextBefore: 2),
          servingPage([1]),
        ],
        onRequest: requests.add,
      );
      addTearDown(bloc.close);
      await start(bloc);

      final states = expectLater(
        bloc.stream,
        emitsInOrder([
          older(DeviceEventsStatus.loading, [3, 2], nextBefore: 2),
          older(DeviceEventsStatus.loaded, [3, 2, 1]),
        ]),
      );
      bloc.add(const OlderDeviceEventsRequested());

      await states;
      expect(requests.last.url.queryParameters['before'], '2');
    });

    test('keeps the events when the older page fails, and retries the same page', () async {
      final observer = recordErrors();
      final requests = <http.BaseRequest>[];
      final bloc = blocFor(
        pages: [
          servingPage([3, 2], nextBefore: 2),
          unavailable,
          servingPage([1]),
        ],
        onRequest: requests.add,
      );
      addTearDown(bloc.close);
      await start(bloc);

      final failed = expectLater(
        bloc.stream,
        emitsThrough(older(DeviceEventsStatus.failed, [3, 2], nextBefore: 2)),
      );
      bloc.add(const OlderDeviceEventsRequested());
      await failed;

      final retried = expectLater(
        bloc.stream,
        emitsThrough(
          isA<DeviceEventsState>().having(
            (state) => state.events.map((event) => event.id),
            'event ids',
            [3, 2, 1],
          ),
        ),
      );
      bloc.add(const OlderDeviceEventsRequested());
      await retried;

      expect(observer.errors, [isA<HearthClientException>()]);
      final befores = requests.where((request) => !isStream(request)).skip(1);
      expect(befores.map((request) => request.url.queryParameters['before']), ['2', '2']);
    });

    test('keeps the live events that arrive while the older page loads', () async {
      final olderPage = StreamController<String>();
      final live = StreamController<String>();
      addTearDown(live.close);
      final bloc = blocFor(
        pages: [
          servingPage([5, 4], nextBefore: 4),
          serving(olderPage.stream),
        ],
        connections: [serving(live.stream)],
      );
      addTearDown(bloc.close);
      await start(bloc);

      bloc.add(const OlderDeviceEventsRequested());
      live.add(streamed(6));
      await bloc.stream.firstWhere((state) => state.events.length == 3);
      final loaded = bloc.stream.firstWhere((state) => state.events.length == 4);
      olderPage.add(page([3]));
      await olderPage.close();

      expect((await loaded).events.map((event) => event.id), [6, 5, 4, 3]);
    });
  });
}
