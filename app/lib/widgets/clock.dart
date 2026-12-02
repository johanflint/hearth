import 'dart:async';

import 'package:clock/clock.dart' show clock;
import 'package:material_ui/material_ui.dart';

class Clock extends StatefulWidget {
  const Clock({super.key, required this.builder, this.interval = const Duration(seconds: 30)});

  final Widget Function(BuildContext context, DateTime now) builder;
  final Duration interval;

  @override
  State<Clock> createState() => _ClockState();
}

class _ClockState extends State<Clock> {
  late Timer _timer;

  @override
  void initState() {
    super.initState();
    _timer = _start();
  }

  @override
  void didUpdateWidget(Clock oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (widget.interval != oldWidget.interval) {
      _timer.cancel();
      _timer = _start();
    }
  }

  Timer _start() => Timer.periodic(widget.interval, (_) => setState(() {}));

  @override
  void dispose() {
    _timer.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => widget.builder(context, clock.now());
}
