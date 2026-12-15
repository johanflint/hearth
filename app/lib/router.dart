import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:go_router/go_router.dart';
import 'package:hearth_app/features/devices/detail/device_detail_page.dart';
import 'package:hearth_app/features/devices/devices_bloc.dart';
import 'package:hearth_app/features/devices/list/devices_page.dart';

GoRouter createRouter() => GoRouter(
  initialLocation: '/devices',
  routes: [
    ShellRoute(
      builder: (context, state, child) => BlocProvider(
        create: (context) =>
            DevicesBloc(context.read(), context.read())..add(const DevicesStarted()),
        child: child,
      ),
      routes: [
        GoRoute(
          path: '/devices',
          builder: (context, state) => const DevicesPage(),
          routes: [
            GoRoute(
              path: ':id',
              builder: (context, state) => DeviceDetailPage(deviceId: state.pathParameters['id']!),
            ),
          ],
        ),
      ],
    ),
  ],
);
