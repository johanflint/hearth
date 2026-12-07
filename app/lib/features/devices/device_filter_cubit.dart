import 'package:flutter/foundation.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:hearth_app/features/devices/device_filter.dart';

class DeviceFilterCubit extends Cubit<DeviceFilterState> {
  DeviceFilterCubit(super.initialState);

  void select(DeviceFilter type) => emit(DeviceFilterState(type: type, search: state.search));

  void search(String search) => emit(DeviceFilterState(type: state.type, search: search));

  void clearSearch() => search('');
}

@immutable
final class DeviceFilterState {
  const DeviceFilterState({this.type = .all, this.search = ''});

  final DeviceFilter type;
  final String search;
}
