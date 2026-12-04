import 'dart:developer' as developer;

import 'package:flutter/foundation.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:hearth_app/core/device_repository.dart';
import 'package:hearth_app/core/group_repository.dart';
import 'package:hearth_app/core/hearth_client.dart';
import 'package:hearth_app/features/devices/devices_bloc.dart';
import 'package:hearth_app/features/devices/devices_page.dart';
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

  final client = HearthClient(
    baseUrl: Uri.parse(const String.fromEnvironment('HEARTH_URL')),
    token: const String.fromEnvironment('HEARTH_TOKEN'),
  );

  runApp(App(deviceRepository: DeviceRepository(client), groupRepository: GroupRepository(client)));
}

class App extends StatelessWidget {
  const App({super.key, required this.deviceRepository, required this.groupRepository});

  final DeviceRepository deviceRepository;
  final GroupRepository groupRepository;

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: 'Hearth',
      theme: hearthTheme(Brightness.light),
      darkTheme: hearthTheme(Brightness.dark),
      home: MultiRepositoryProvider(
        providers: [
          RepositoryProvider.value(value: deviceRepository),
          RepositoryProvider.value(value: groupRepository),
        ],
        child: BlocProvider(
          create: (context) =>
              DevicesBloc(context.read(), context.read())..add(const DevicesStarted()),
          child: const DevicesPage(),
        ),
      ),
    );
  }
}
