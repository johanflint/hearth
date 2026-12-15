import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/features/devices/list/date_time_extension.dart';

void main() {
  group('DateTime.timeAgo', () {
    final now = DateTime.utc(2026, 12, 2, 20);
    String ago(Duration duration) => now.subtract(duration).timeAgo(now);

    test('is just now within the first minute', () {
      expect(ago(Duration.zero), 'just now');
      expect(ago(const Duration(seconds: 59)), 'just now');
    });

    test('is just now when the time lies ahead because of clock skew', () {
      expect(ago(const Duration(seconds: -90)), 'just now');
    });

    test('counts whole minutes within the first hour', () {
      expect(ago(const Duration(minutes: 1)), '1 min ago');
      expect(ago(const Duration(minutes: 59, seconds: 59)), '59 min ago');
    });

    test('counts whole hours within the first day', () {
      expect(ago(const Duration(hours: 1)), '1 hr ago');
      expect(ago(const Duration(hours: 23, minutes: 59)), '23 hr ago');
    });

    test('is one day for the whole second day', () {
      expect(ago(const Duration(days: 1)), '1 day ago');
      expect(ago(const Duration(days: 1, hours: 23, minutes: 59)), '1 day ago');
    });

    test('counts whole days from the third day', () {
      expect(ago(const Duration(days: 2)), '2 days ago');
      expect(ago(const Duration(days: 99, hours: 23)), '99 days ago');
    });

    test('is long ago from 100 days on', () {
      expect(ago(const Duration(days: 100)), 'long ago');
    });

    test('compares instants regardless of time zone', () {
      final then = DateTime.parse('2026-12-02T19:58:00Z').toLocal();

      expect(then.timeAgo(now), '2 min ago');
    });
  });
}
