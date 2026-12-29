import 'dart:async';

import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/core/device_repository.dart';
import 'package:hearth_app/core/hearth_client.dart';
import 'package:hearth_app/domain/claim.dart';
import 'package:hearth_app/features/devices/detail/claim_card.dart';
import 'package:hearth_app/features/devices/detail/claim_release_cubit.dart';
import 'package:hearth_app/theme/hearth_theme.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:material_ui/material_ui.dart';

Claim claimBy(ClaimOrigin origin) => Claim(origin: origin, claimedAt: DateTime.utc(2026, 12, 2));

void main() {
  Future<void> pumpCard(
    WidgetTester tester,
    Claim claim, {
    Future<http.Response> Function()? respond,
  }) => tester.pumpWidget(
    MaterialApp(
      theme: hearthTheme(.light),
      home: Scaffold(
        body: BlocProvider(
          create: (_) => ClaimReleaseCubit(
            DeviceRepository(
              HearthClient(
                baseUrl: Uri.parse('http://hearth.local:8080'),
                token: 'secret',
                client: MockClient(
                  (_) => (respond ?? () => Future.value(http.Response('', 204)))(),
                ),
              ),
            ),
            deviceId: 'light-1',
          ),
          child: ClaimCard(claim: claim),
        ),
      ),
    ),
  );

  group('ClaimCard', () {
    testWidgets('pauses flows for a manual claim', (tester) async {
      await pumpCard(tester, claimBy(const ExternalClaimOrigin()));

      expect(find.text('Under manual control'), findsOneWidget);
      expect(find.text('Flows are paused for this device until you release it.'), findsOneWidget);
    });

    testWidgets('pauses the other flows for a claim held by a flow', (tester) async {
      await pumpCard(tester, claimBy(const FlowsClaimOrigin(['evening'])));

      expect(find.text('Held by 1 flow'), findsOneWidget);
      expect(
        find.text('Other flows are paused for this device until you release it.'),
        findsOneWidget,
      );
    });

    testWidgets('counts the flows holding the claim', (tester) async {
      await pumpCard(tester, claimBy(const FlowsClaimOrigin(['evening', 'away'])));

      expect(find.text('Held by 2 flows'), findsOneWidget);
    });

    testWidgets('pauses flows for a claim it does not know', (tester) async {
      await pumpCard(tester, claimBy(const UnknownClaimOrigin()));

      expect(find.text('Claimed'), findsOneWidget);
      expect(find.text('Flows are paused for this device until you release it.'), findsOneWidget);
    });

    testWidgets('hides as soon as the release starts', (tester) async {
      final response = Completer<http.Response>();
      await pumpCard(tester, claimBy(const ExternalClaimOrigin()), respond: () => response.future);

      await tester.tap(find.text('Release'));
      await tester.pump();

      expect(find.text('Under manual control'), findsNothing);
      response.complete(http.Response('', 204));
    });

    testWidgets('stays hidden once released', (tester) async {
      await pumpCard(tester, claimBy(const ExternalClaimOrigin()));

      await tester.tap(find.text('Release'));
      await tester.pumpAndSettle();

      expect(find.text('Under manual control'), findsNothing);
      expect(find.byType(SnackBar), findsNothing);
    });

    for (final (name, status, message) in [
      ('without the permission', 403, "You're not allowed to release claims"),
      ('when the release fails', 503, "Couldn't release the claim"),
    ]) {
      testWidgets('comes back with a message $name', (tester) async {
        await pumpCard(
          tester,
          claimBy(const ExternalClaimOrigin()),
          respond: () => Future.value(http.Response('', status)),
        );

        await tester.tap(find.text('Release'));
        await tester.pumpAndSettle();

        expect(find.text('Under manual control'), findsOneWidget);
        expect(find.text(message), findsOneWidget);
      });
    }
  });
}
