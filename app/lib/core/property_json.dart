import 'package:hearth_app/domain/property.dart';
import 'package:hearth_app/domain/property_value.dart';

Property propertyFromJson(Map<String, Object?> json) {
  final name = json['name']! as String;
  final type = _propertyType(json['propertyType']);
  final readonly = json['readonly']! as bool;
  final changedAt = DateTime.tryParse(json['changedAt'] as String? ?? '');

  return switch (json['kind']) {
    'boolean' => BooleanProperty(
      name: name,
      type: type,
      readonly: readonly,
      changedAt: changedAt,
      value: json['value']! as bool,
    ),
    'color' => _colorProperty(
      json,
      name: name,
      type: type,
      readonly: readonly,
      changedAt: changedAt,
    ),
    'dateTime' => DateTimeProperty(
      name: name,
      type: type,
      readonly: readonly,
      changedAt: changedAt,
      value: DateTime.tryParse(json['value'] as String? ?? ''),
    ),
    'enum' => EnumValueProperty(
      name: name,
      type: type,
      readonly: readonly,
      changedAt: changedAt,
      value: json['value'] as String?,
      allowedValues: List.unmodifiable((json['allowedValues']! as List<Object?>).cast<String>()),
    ),
    'number' => NumberProperty(
      name: name,
      type: type,
      readonly: readonly,
      changedAt: changedAt,
      unit: _unit(json['unit']),
      value: (json['value'] as num?)?.toDouble(),
      minimum: (json['minimum'] as num?)?.toDouble(),
      maximum: (json['maximum'] as num?)?.toDouble(),
    ),
    final kind => throw FormatException('Unknown property kind "$kind"'),
  };
}

ColorProperty _colorProperty(
  Map<String, Object?> json, {
  required String name,
  required PropertyType type,
  required bool readonly,
  required DateTime? changedAt,
}) {
  final (:x, :y) = _coordinate(json['xy']);
  return ColorProperty(
    name: name,
    type: type,
    readonly: readonly,
    changedAt: changedAt,
    x: x,
    y: y,
    gamut: _gamut(json['gamut']),
  );
}

PropertyType _propertyType(Object? wireName) => switch (wireName) {
  'batteryLevel' => .batteryLevel,
  'batteryState' => .batteryState,
  'brightness' => .brightness,
  'button' => .button,
  'buttonLastChanged' => .buttonLastChanged,
  'color' => .color,
  'colorTemperature' => .colorTemperature,
  'contactSensor' => .contactSensor,
  'contactSensorLastChanged' => .contactSensorLastChanged,
  'connectivity' => .connectivity,
  'enabled' => .enabled,
  'illuminance' => .illuminance,
  'illuminanceLastChanged' => .illuminanceLastChanged,
  'motion' => .motion,
  'motionLastChanged' => .motionLastChanged,
  'motionSensitivity' => .motionSensitivity,
  'on' => .on,
  'presence' => .presence,
  'tampered' => .tampered,
  'tamperedLastChanged' => .tamperedLastChanged,
  'temperature' => .temperature,
  'temperatureLastChanged' => .temperatureLastChanged,
  _ => .unknown,
};

PropertyValue propertyValueFromJson(Map<String, Object?> json) => switch (json['kind']) {
  'boolean' => BooleanValue(json['value']! as bool),
  'color' => _colorValue(json['xy']),
  'dateTime' => DateTimeValue(DateTime.parse(json['value']! as String)),
  'enum' => EnumValue(json['value']! as String),
  'number' => NumberValue((json['value']! as num).toDouble()),
  final kind => throw FormatException('Unknown property value kind "$kind"'),
};

ColorValue _colorValue(Object? json) {
  final (:x, :y) = _coordinate(json);
  return ColorValue(x: x, y: y);
}

({double x, double y}) _coordinate(Object? json) {
  final map = json! as Map<String, Object?>;
  return (x: (map['x']! as num).toDouble(), y: (map['y']! as num).toDouble());
}

Gamut? _gamut(Object? json) {
  if (json == null) {
    return null;
  }
  final map = json as Map<String, Object?>;
  return Gamut(
    red: _coordinate(map['red']),
    green: _coordinate(map['green']),
    blue: _coordinate(map['blue']),
  );
}

Unit _unit(Object? wireName) => switch (wireName) {
  'percentage' => .percentage,
  'lux' => .lux,
  'degreesCelsius' => .degreesCelsius,
  'kelvin' => .kelvin,
  _ => .none,
};
