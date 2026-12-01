import 'dart:developer' as developer;

import 'package:flutter/foundation.dart';
import 'package:hearth_app/home_page.dart';
import 'package:hearth_app/theme/hearth_theme.dart';
import 'package:logging/logging.dart';
import 'package:material_ui/material_ui.dart';

void main() {
  Logger.root.level = kReleaseMode ? Level.INFO : Level.ALL;
  Logger.root.onRecord.listen(
    (record) => developer.log(
      record.message,
      time: record.time,
      level: record.level.value,
      name: record.loggerName,
      error: record.error,
      stackTrace: record.stackTrace,
    ),
  );

  runApp(const App());
}

class App extends StatelessWidget {
  const App({super.key});

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: 'Hearth',
      theme: hearthTheme(Brightness.light),
      darkTheme: hearthTheme(Brightness.dark),
      home: const HomePage(),
    );
  }
}
