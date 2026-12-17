import 'package:flutter/foundation.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:hearth_app/features/devices/list/device_filter.dart';

class DeviceFilterCubit extends Cubit<DeviceFilterState> {
  DeviceFilterCubit(super.initialState);

  void select(DeviceFilter type) => emit(state.copyWith(type: type));

  void search(String search) => emit(state.copyWith(search: search));

  void clearSearch() => search('');

  void toggleUnreachable() => emit(state.copyWith(unreachableOnly: !state.unreachableOnly));

  void clearUnreachable() {
    if (state.unreachableOnly) {
      emit(state.copyWith(unreachableOnly: false));
    }
  }
}

@immutable
final class DeviceFilterState {
  const DeviceFilterState({this.type = .all, this.search = '', this.unreachableOnly = false});

  final DeviceFilter type;
  final String search;
  final bool unreachableOnly;

  DeviceFilterState copyWith({DeviceFilter? type, String? search, bool? unreachableOnly}) =>
      DeviceFilterState(
        type: type ?? this.type,
        search: search ?? this.search,
        unreachableOnly: unreachableOnly ?? this.unreachableOnly,
      );
}
