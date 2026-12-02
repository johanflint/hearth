import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/widgets/clock.dart';
import 'package:material_ui/material_ui.dart';

void main() {
  Future<List<DateTime>> pumpClock(WidgetTester tester, {Duration? interval}) async {
    final builds = <DateTime>[];
    Widget builder(BuildContext context, DateTime now) {
      builds.add(now);
      return const SizedBox.shrink();
    }

    await tester.pumpWidget(
      interval == null ? Clock(builder: builder) : Clock(interval: interval, builder: builder),
    );
    return builds;
  }

  testWidgets('rebuilds every 30 seconds by default', (tester) async {
    final builds = await pumpClock(tester);

    await tester.pump(const Duration(seconds: 29));
    expect(builds, hasLength(1));

    await tester.pump(const Duration(seconds: 1));
    expect(builds, hasLength(2));

    await tester.pump(const Duration(seconds: 30));
    expect(builds, hasLength(3));
  });

  testWidgets('rebuilds at the given interval', (tester) async {
    final builds = await pumpClock(tester, interval: const Duration(minutes: 1));

    await tester.pump(const Duration(seconds: 30));
    expect(builds, hasLength(1));

    await tester.pump(const Duration(seconds: 30));
    expect(builds, hasLength(2));
  });

  testWidgets('passes the time of each build', (tester) async {
    final builds = await pumpClock(tester);

    await tester.pump(const Duration(seconds: 30));

    expect(builds.last.difference(builds.first), const Duration(seconds: 30));
  });

  testWidgets('stops ticking once removed', (tester) async {
    final builds = await pumpClock(tester);

    await tester.pumpWidget(const SizedBox.shrink());
    await tester.pump(const Duration(minutes: 1));

    expect(builds, hasLength(1));
  });

  testWidgets('restarts at a new interval', (tester) async {
    var builds = 0;
    Widget clockAt(Duration interval) => Clock(
      interval: interval,
      builder: (context, now) {
        builds++;
        return const SizedBox.shrink();
      },
    );
    await tester.pumpWidget(clockAt(const Duration(seconds: 10)));

    await tester.pumpWidget(clockAt(const Duration(minutes: 1)));
    await tester.pump(const Duration(seconds: 10));
    expect(builds, 2, reason: 'the old interval no longer ticks');

    await tester.pump(const Duration(seconds: 50));
    expect(builds, 3);
  });
}
