import 'package:hearth_app/domain/property.dart';

extension UnitLabel on Unit {
  String toLabel() => switch (this) {
    Unit.percentage => '%',
    Unit.lux => 'lx',
    Unit.degreesCelsius => '°C',
    Unit.kelvin => 'K',
    Unit.none => '',
  };
}
