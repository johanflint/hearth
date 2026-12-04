import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:hearth_app/features/devices/device_filter.dart';

class DeviceFilterCubit extends Cubit<DeviceFilter> {
  DeviceFilterCubit(super.initialState);

  void select(DeviceFilter filter) => emit(filter);
}
