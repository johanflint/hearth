import 'dart:async';

import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/core/device_repository.dart';
import 'package:hearth_app/core/hearth_client.dart';
import 'package:hearth_app/features/devices/detail/claim_release_cubit.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';

/// Answers every release with the next of [responses], so a test decides when and how it ends.
/// Each response is created once its request arrives, so a failure is never left unhandled.
ClaimReleaseCubit cubitFor(
  List<Future<http.Response> Function()> responses, {
  void Function(http.Request request)? onRequest,
}) {
  final remaining = [...responses];
  final client = HearthClient(
    baseUrl: Uri.parse('http://hearth.local:8080'),
    token: 'secret',
    client: MockClient((request) {
      onRequest?.call(request);
      return remaining.removeAt(0)();
    }),
  );
  return ClaimReleaseCubit(DeviceRepository(client), deviceId: 'light 1');
}

Future<http.Response> Function() respond(int status) =>
    () => Future.value(http.Response('', status));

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
  // A cubit picks up the observer when it is created
  final observer = ErrorRecorder();
  Bloc.observer = observer;
  addTearDown(() => Bloc.observer = const _NoObserver());
  return observer;
}

void main() {
  test('releases the claim of the device', () async {
    final requests = <http.Request>[];
    final cubit = cubitFor([respond(204)], onRequest: requests.add);
    addTearDown(cubit.close);

    final states = expectLater(
      cubit.stream,
      emitsInOrder([ClaimReleaseStatus.releasing, ClaimReleaseStatus.released]),
    );
    await cubit.release();

    await states;
    expect(requests.single.method, 'DELETE');
    expect(requests.single.url.path, '/api/devices/light%201/claim');
  });

  test('is forbidden without the permission to release claims', () async {
    final observer = recordErrors();
    final cubit = cubitFor([respond(403)]);
    addTearDown(cubit.close);

    await cubit.release();

    expect(cubit.state, ClaimReleaseStatus.forbidden);
    expect(observer.errors.single, isA<HearthClientException>());
  });

  test('fails on any other status', () async {
    final observer = recordErrors();
    final cubit = cubitFor([respond(409)]);
    addTearDown(cubit.close);

    await cubit.release();

    expect(cubit.state, ClaimReleaseStatus.failed);
    expect(observer.errors.single, isA<HearthClientException>());
  });

  test('fails when the server is unreachable', () async {
    final observer = recordErrors();
    final cubit = cubitFor([() => Future.error(http.ClientException('Connection refused'))]);
    addTearDown(cubit.close);

    await cubit.release();

    expect(cubit.state, ClaimReleaseStatus.failed);
    expect(observer.errors.single, isA<http.ClientException>());
  });

  test('can be retried after a failure', () async {
    final cubit = cubitFor([respond(503), respond(204)]);
    addTearDown(cubit.close);
    await cubit.release();

    await cubit.release();

    expect(cubit.state, ClaimReleaseStatus.released);
  });

  test('ignores a release while one is in flight', () async {
    final response = Completer<http.Response>();
    final requests = <http.Request>[];
    final cubit = cubitFor([() => response.future], onRequest: requests.add);
    addTearDown(cubit.close);

    final first = cubit.release();
    await cubit.release();
    response.complete(http.Response('', 204));
    await first;

    expect(requests, hasLength(1));
    expect(cubit.state, ClaimReleaseStatus.released);
  });

  test('ignores a release once released', () async {
    final requests = <http.Request>[];
    final cubit = cubitFor([respond(204)], onRequest: requests.add);
    addTearDown(cubit.close);
    await cubit.release();

    await cubit.release();

    expect(requests, hasLength(1));
    expect(cubit.state, ClaimReleaseStatus.released);
  });

  // The claimChanged usually arrives before the response, which removes the card and closes the cubit
  group('closed while releasing', () {
    for (final (name, status) in [('succeeds', 204), ('fails', 503)]) {
      test('ends quietly when the release $name', () async {
        final observer = recordErrors();
        final response = Completer<http.Response>();
        final cubit = cubitFor([() => response.future]);

        final release = cubit.release();
        await cubit.close();
        response.complete(http.Response('', status));

        await expectLater(release, completes);
        expect(observer.errors.whereType<StateError>(), isEmpty);
      });
    }
  });
}
