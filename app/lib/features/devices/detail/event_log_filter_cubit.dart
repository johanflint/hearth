import 'package:flutter/foundation.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:hearth_app/features/devices/detail/event_log_filter.dart';

class EventLogFilterCubit extends Cubit<EventLogFilterState> {
  EventLogFilterCubit(super.initialState);

  void select(EventLogFilter type) => emit(state.copyWith(type: type));
}

@immutable
final class EventLogFilterState {
  const EventLogFilterState({this.type = .all});

  final EventLogFilter type;

  EventLogFilterState copyWith({EventLogFilter? type}) =>
      EventLogFilterState(type: type ?? this.type);
}
