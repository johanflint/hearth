import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/core/server_sent_events.dart';

Future<List<ServerSentEvent>> parse(String text) =>
    Stream.fromIterable(const LineSplitter().convert(text)).transform(serverSentEvents()).toList();

void main() {
  test('names an unnamed event message', () async {
    expect(await parse('data: x\n\n'), [(name: 'message', data: 'x')]);
  });

  test('ignores the fields it does not use', () async {
    expect(await parse('id: 7\nretry: 1000\ndata: x\n\n'), [(name: 'message', data: 'x')]);
  });

  test('drops only the first space after the colon', () async {
    expect(await parse('data:  x\n\n'), [(name: 'message', data: ' x')]);
  });

  test('reads a field without a colon as an empty value', () async {
    expect(await parse('data\n\n'), [(name: 'message', data: '')]);
  });

  test("doesn't carry a name over to the next event", () async {
    expect(await parse('event: a\ndata: 1\n\ndata: 2\n\n'), [
      (name: 'a', data: '1'),
      (name: 'message', data: '2'),
    ]);
  });

  test('dispatches nothing for blank lines between events', () async {
    expect(await parse('\n\ndata: x\n\n\n\n'), [(name: 'message', data: 'x')]);
  });
}
