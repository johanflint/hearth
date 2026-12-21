import 'dart:developer' as developer;

import 'package:flutter/foundation.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:go_router/go_router.dart';
import 'package:hearth_app/core/device_repository.dart';
import 'package:hearth_app/core/event_log_repository.dart';
import 'package:hearth_app/core/group_repository.dart';
import 'package:hearth_app/core/hearth_client.dart';
import 'package:hearth_app/router.dart';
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

  runApp(
    App(
      deviceRepository: DeviceRepository(client),
      groupRepository: GroupRepository(client),
      eventLogRepository: EventLogRepository(client),
      router: createRouter(),
    ),
  );
}

class App extends StatelessWidget {
  const App({
    super.key,
    required this.deviceRepository,
    required this.groupRepository,
    required this.eventLogRepository,
    required this.router,
  });

  final DeviceRepository deviceRepository;
  final GroupRepository groupRepository;
  final EventLogRepository eventLogRepository;
  final GoRouter router;

  @override
  Widget build(BuildContext context) {
    return MultiRepositoryProvider(
      providers: [
        RepositoryProvider.value(value: deviceRepository),
        RepositoryProvider.value(value: groupRepository),
        RepositoryProvider.value(value: eventLogRepository),
      ],
      child: MaterialApp.router(
        title: 'Hearth',
        theme: hearthTheme(Brightness.light),
        darkTheme: hearthTheme(Brightness.dark),
        routerConfig: router,
      ),
    );
  }
}
