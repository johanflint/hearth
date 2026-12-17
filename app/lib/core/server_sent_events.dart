import 'dart:async';

/// An event of a `text/event-stream`, named `message` when the server didn't name it.
typedef ServerSentEvent = ({String name, String data});

/// Turns the lines of a `text/event-stream` into its events, ignoring comments and fields other
/// than `event` and `data`. Follows https://html.spec.whatwg.org/multipage/server-sent-events.html
StreamTransformer<String, ServerSentEvent> serverSentEvents() {
  String? name;
  final data = <String>[];

  return StreamTransformer.fromHandlers(
    handleData: (line, sink) {
      if (line.isEmpty) {
        if (name != null || data.isNotEmpty) {
          sink.add((name: name ?? 'message', data: data.join('\n')));
        }
        name = null;
        data.clear();
        return;
      }

      final colon = line.indexOf(':');
      if (colon == 0) {
        return; // A keep-alive comment
      }

      // Per the spec a line without a colon is a field with an empty value, and only a single
      // space after the colon is dropped
      final field = colon == -1 ? line : line.substring(0, colon);
      final value = colon == -1 ? '' : line.substring(colon + 1).removePrefix(' ');
      switch (field) {
        case 'event':
          name = value;
        case 'data':
          data.add(value);
      }
    },
  );
}

extension on String {
  String removePrefix(String prefix) => startsWith(prefix) ? substring(prefix.length) : this;
}
