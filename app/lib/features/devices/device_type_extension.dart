import 'package:hearth_app/domain/device.dart';

extension DeviceTypeSectionLabel on DeviceType {
  String get toSectionLabel => switch (this) {
    .light => 'Lights',
    .motionSensor => 'Motion sensors',
    .remote => 'Remotes',
    .contactSensor => 'Contact sensors',
    .smartSwitch => 'Switches',
    .presenceSensor => 'Presence sensors',
    .unknown => 'Unknown',
  };
}
