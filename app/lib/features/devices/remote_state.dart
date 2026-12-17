import 'package:collection/collection.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/property.dart';
import 'package:hearth_app/domain/property_key.dart';

class RemoteState {
  const RemoteState({this.buttons = const [], this.batteryLevel});

  factory RemoteState.of(Device device) => RemoteState(
    buttons: device.properties.values
        .whereType<DateTimeProperty>()
        .where((property) => property.type == .buttonLastChanged)
        .map(_button)
        .nonNulls
        .sortedBy((button) => button.number),
    batteryLevel: device.property(PropertyKeys.batteryLevel),
  );

  /// Sorted by number.
  final List<RemoteButton> buttons;

  final NumberProperty? batteryLevel;

  /// Null until any button has been pressed.
  RemoteButton? get lastPressed => buttons
      .where((button) => button.lastPressed != null)
      .sortedBy((button) => button.lastPressed!)
      .lastOrNull;
}

class RemoteButton {
  const RemoteButton({required this.number, this.lastPressed});

  final int number;

  /// Null until the button has been pressed.
  final DateTime? lastPressed;
}

// The server names these `button<number>LastChanged`, numbered as printed on the remote
final _buttonLastChangedName = RegExp(r'^button(\d+)LastChanged$');

RemoteButton? _button(DateTimeProperty property) {
  final number = _buttonLastChangedName.firstMatch(property.name)?.group(1);
  return number == null
      ? null
      : RemoteButton(number: int.parse(number), lastPressed: property.value);
}
