import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:go_router/go_router.dart';
import 'package:hearth_app/features/devices/devices_bloc.dart';
import 'package:hearth_app/features/devices/devices_page.dart';

GoRouter createRouter() => GoRouter(
  initialLocation: '/devices',
  routes: [
    GoRoute(
      path: '/devices',
      builder: (context, state) => BlocProvider(
        create: (context) =>
            DevicesBloc(context.read(), context.read())..add(const DevicesStarted()),
        child: const DevicesPage(),
      ),
    ),
  ],
);
