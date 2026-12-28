import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/property.dart';
import 'package:hearth_app/domain/property_key.dart';
import 'package:hearth_app/features/devices/list/device_row_model.dart';
import 'package:material_ui/material_ui.dart' hide ColorProperty;

// Points on and off the black body curve
const warmWhiteXy = (x: 0.4599, y: 0.4106); // 2700 K
const redXy = (x: 0.675, y: 0.322);
const neutralXy = (x: 0.3127, y: 0.3290); // D65, renders as white

final now = DateTime.utc(2026, 12, 2, 20);

Device lightWith({
  bool? on,
  String? connectivity,
  double? brightness,
  double? kelvin,
  ({double x, double y})? xy,
}) => Device(
  id: 'light-1',
  integrationId: 'hue',
  type: .light,
  manufacturer: 'Signify',
  modelId: 'LCA001',
  productName: 'Hue color lamp',
  name: 'OmniGlow',
  claimable: false,
  properties: {
    if (on != null) 'on': BooleanProperty(name: 'on', type: .on, readonly: false, value: on),
    if (connectivity != null)
      'connectivity': EnumValueProperty(
        name: 'connectivity',
        type: .connectivity,
        readonly: true,
        value: connectivity,
        allowedValues: const ['connected', 'issues', 'disconnected', 'unknown'],
      ),
    if (brightness != null)
      'brightness': NumberProperty(
        name: 'brightness',
        type: .brightness,
        readonly: false,
        unit: .percentage,
        value: brightness,
      ),
    if (kelvin != null)
      'colorTemperature': NumberProperty(
        name: 'colorTemperature',
        type: .colorTemperature,
        readonly: false,
        unit: .kelvin,
        value: kelvin,
      ),
    if (xy != null)
      'color': ColorProperty(name: 'color', type: .color, readonly: false, x: xy.x, y: xy.y),
  },
);

Device motionSensorWith({
  bool? motion,
  String? connectivity,
  DateTime? lastChanged,
  String? batteryState,
  double? batteryLevel,
}) => Device(
  id: 'sensor-1',
  integrationId: 'hue',
  type: .motionSensor,
  manufacturer: 'Signify',
  modelId: 'SML001',
  productName: 'Hue motion sensor',
  name: 'Hallway sensor',
  claimable: false,
  properties: {
    if (motion != null)
      'motion': BooleanProperty(name: 'motion', type: .motion, readonly: true, value: motion),
    if (connectivity != null)
      'connectivity': EnumValueProperty(
        name: 'connectivity',
        type: .connectivity,
        readonly: true,
        value: connectivity,
        allowedValues: const ['connected', 'issues', 'disconnected', 'unknown'],
      ),
    if (lastChanged != null)
      'motionLastChanged': DateTimeProperty(
        name: 'motionLastChanged',
        type: .motionLastChanged,
        readonly: true,
        value: lastChanged,
      ),
    if (batteryState != null)
      'batteryState': EnumValueProperty(
        name: 'batteryState',
        type: .batteryState,
        readonly: true,
        value: batteryState,
        allowedValues: const ['normal', 'low', 'critical'],
      ),
    if (batteryLevel != null)
      'batteryLevel': NumberProperty(
        name: 'batteryLevel',
        type: .batteryLevel,
        readonly: true,
        unit: .percentage,
        value: batteryLevel,
      ),
  },
);

Device remoteWith({
  String? connectivity,
  String? batteryState,
  double? batteryLevel,
  Map<int, DateTime?> buttonsLastChanged = const {},
}) => Device(
  id: 'remote-1',
  integrationId: 'hue',
  type: .remote,
  manufacturer: 'Signify',
  modelId: 'RWL022',
  productName: 'Hue dimmer switch',
  name: 'Bedroom dimmer',
  claimable: false,
  properties: {
    if (connectivity != null)
      'connectivity': EnumValueProperty(
        name: 'connectivity',
        type: .connectivity,
        readonly: true,
        value: connectivity,
        allowedValues: const ['connected', 'issues', 'disconnected', 'unknown'],
      ),
    if (batteryState != null)
      'batteryState': EnumValueProperty(
        name: 'batteryState',
        type: .batteryState,
        readonly: true,
        value: batteryState,
        allowedValues: const ['normal', 'low', 'critical'],
      ),
    if (batteryLevel != null)
      'batteryLevel': NumberProperty(
        name: 'batteryLevel',
        type: .batteryLevel,
        readonly: true,
        unit: .percentage,
        value: batteryLevel,
      ),
    for (final MapEntry(key: control, value: lastChanged) in buttonsLastChanged.entries)
      'button${control}LastChanged': DateTimeProperty(
        name: 'button${control}LastChanged',
        type: .buttonLastChanged,
        readonly: true,
        value: lastChanged,
      ),
  },
);

Device contactSensorWith({
  String? contact,
  String? connectivity,
  DateTime? lastChanged,
  String? batteryState,
  double? batteryLevel,
}) => Device(
  id: 'contact-1',
  integrationId: 'hue',
  type: .contactSensor,
  manufacturer: 'Signify',
  modelId: 'SOC001',
  productName: 'Hue secure contact sensor',
  name: 'Front door',
  claimable: false,
  properties: {
    if (contact != null)
      'contact': EnumValueProperty(
        name: 'contact',
        type: .contactSensor,
        readonly: true,
        value: contact,
        allowedValues: const ['open', 'closed'],
      ),
    if (connectivity != null)
      'connectivity': EnumValueProperty(
        name: 'connectivity',
        type: .connectivity,
        readonly: true,
        value: connectivity,
        allowedValues: const ['connected', 'issues', 'disconnected', 'unknown'],
      ),
    if (lastChanged != null)
      'contactLastChanged': DateTimeProperty(
        name: 'contactLastChanged',
        type: .contactSensorLastChanged,
        readonly: true,
        value: lastChanged,
      ),
    if (batteryState != null)
      'batteryState': EnumValueProperty(
        name: 'batteryState',
        type: .batteryState,
        readonly: true,
        value: batteryState,
        allowedValues: const ['normal', 'low', 'critical'],
      ),
    if (batteryLevel != null)
      'batteryLevel': NumberProperty(
        name: 'batteryLevel',
        type: .batteryLevel,
        readonly: true,
        unit: .percentage,
        value: batteryLevel,
      ),
  },
);

Device smartSwitchWith({String? connectivity, List<bool> channels = const []}) => Device(
  id: 'switch-1',
  integrationId: 'hue',
  type: .smartSwitch,
  manufacturer: 'Shelly Europe Ltd.',
  modelId: 'S3SW-002P16EU',
  productName: 'Shelly 2PM Gen3',
  name: 'Garden lights',
  claimable: false,
  properties: {
    if (connectivity != null)
      'connectivity': EnumValueProperty(
        name: 'connectivity',
        type: .connectivity,
        readonly: true,
        value: connectivity,
        allowedValues: const ['connected', 'issues', 'disconnected', 'unknown'],
      ),
    for (final (id, on) in channels.indexed)
      'switch$id': BooleanProperty(name: 'switch$id', type: .on, readonly: false, value: on),
  },
);

Device presenceSensorWith({String? connectivity, List<bool> zones = const []}) => Device(
  id: 'presence-1',
  integrationId: 'hue',
  type: .presenceSensor,
  manufacturer: 'Shelly Europe Ltd.',
  modelId: 'S3PS-0010EU',
  productName: 'Shelly Presence Gen4',
  name: 'Study presence',
  claimable: false,
  properties: {
    if (connectivity != null)
      'connectivity': EnumValueProperty(
        name: 'connectivity',
        type: .connectivity,
        readonly: true,
        value: connectivity,
        allowedValues: const ['connected', 'issues', 'disconnected', 'unknown'],
      ),
    for (final (index, occupied) in zones.indexed)
      'presenceZone${200 + index}': BooleanProperty(
        name: 'presenceZone${200 + index}',
        type: .presence,
        readonly: true,
        value: occupied,
      ),
  },
);

Device unknownDeviceWith({String? connectivity, String? batteryState, double? batteryLevel}) =>
    Device(
      id: 'unknown-1',
      integrationId: 'hue',
      type: .unknown,
      manufacturer: 'Acme',
      modelId: 'GDO-1',
      productName: 'Garage door opener',
      name: 'Garage door',
      claimable: false,
      properties: {
        if (connectivity != null)
          'connectivity': EnumValueProperty(
            name: 'connectivity',
            type: .connectivity,
            readonly: true,
            value: connectivity,
            allowedValues: const ['connected', 'issues', 'disconnected', 'unknown'],
          ),
        if (batteryState != null)
          'batteryState': EnumValueProperty(
            name: 'batteryState',
            type: .batteryState,
            readonly: true,
            value: batteryState,
            allowedValues: const ['normal', 'low', 'critical'],
          ),
        if (batteryLevel != null)
          'batteryLevel': NumberProperty(
            name: 'batteryLevel',
            type: .batteryLevel,
            readonly: true,
            unit: .percentage,
            value: batteryLevel,
          ),
      },
    );

void main() {
  group('summarize a light', () {
    test('takes the name and connectivity from the device', () {
      final model = summarize(lightWith(on: true, connectivity: 'issues'), now: now);

      expect(model.name, 'OmniGlow');
      expect(model.connectivity, Connectivity.issues);
    });

    test('is on and lit when connected and on', () {
      final model = summarize(lightWith(on: true, connectivity: 'connected'), now: now);

      expect(model.status, 'On');
      expect(model.lit, isTrue);
    });

    test('is off and unlit when connected and off', () {
      final model = summarize(lightWith(on: false, connectivity: 'connected'), now: now);

      expect(model.status, 'Off');
      expect(model.lit, isFalse);
    });

    test('is off and unlit when the device does not report on', () {
      final model = summarize(lightWith(connectivity: 'connected'), now: now);

      expect(model.status, 'Off');
      expect(model.lit, isFalse);
    });

    test('is unreachable and unlit when disconnected, even if last known on', () {
      final model = summarize(lightWith(on: true, connectivity: 'disconnected'), now: now);

      expect(model.status, 'Unreachable');
      expect(model.lit, isFalse);
    });

    test('reports connection issues but stays lit when on', () {
      final model = summarize(lightWith(on: true, connectivity: 'issues'), now: now);

      expect(model.status, 'Connection issues');
      expect(model.lit, isTrue);
    });

    test('reports connection issues and is unlit when off', () {
      final model = summarize(lightWith(on: false, connectivity: 'issues'), now: now);

      expect(model.status, 'Connection issues');
      expect(model.lit, isFalse);
    });

    test('shows the on state when connectivity is unknown', () {
      final model = summarize(lightWith(on: true), now: now);

      expect(model.connectivity, Connectivity.unknown);
      expect(model.status, 'On');
      expect(model.lit, isTrue);
    });
  });

  group('summarize the details of a light', () {
    DeviceRowModel summarizeOn({double? brightness, double? kelvin, ({double x, double y})? xy}) =>
        summarize(
          lightWith(
            on: true,
            connectivity: 'connected',
            brightness: brightness,
            kelvin: kelvin,
            xy: xy,
          ),
          now: now,
        );

    test('shows the brightness and colour temperature of white light', () {
      final model = summarizeOn(brightness: 72, kelvin: 2700, xy: warmWhiteXy);

      expect(model.status, '72% · warm white');
      expect(model.tint, isNull);
    });

    test('names the colour, not the colour temperature, of a lamp showing a colour', () {
      final model = summarizeOn(brightness: 40, kelvin: 2700, xy: redXy);

      expect(model.status, '40% · red');
      expect(model.tint, isNotNull);
    });

    test('shows a colour when the lamp has no colour temperature', () {
      final model = summarizeOn(xy: redXy);

      expect(model.status, 'red');
      expect(model.tint, isNotNull);
    });

    test('does not name a pale colour after a colour temperature that is out of date', () {
      final model = summarizeOn(brightness: 50, kelvin: 2200, xy: neutralXy);

      expect(model.status, '50%');
      expect(model.tint, isNotNull);
    });

    test('shows only the brightness of a dimmable lamp', () {
      expect(summarizeOn(brightness: 72.4).status, '72%');
    });

    test('never shows 0% for a lamp that is on', () {
      expect(summarizeOn(brightness: 0.4).status, '1%');
    });

    test('rounds the brightness to the nearest percent', () {
      expect(summarizeOn(brightness: 99.6).status, '100%');
    });

    test('leaves out a brightness without a value', () {
      final device = lightWith(on: true, connectivity: 'connected', kelvin: 2700).withProperty(
        const NumberProperty(
          name: 'brightness',
          type: .brightness,
          readonly: false,
          unit: .percentage,
          value: null,
        ),
      );

      expect(summarize(device, now: now).status, 'warm white');
    });

    test('shows on for a pale colour without other details', () {
      final model = summarizeOn(xy: neutralXy);

      expect(model.status, 'On');
      expect(model.tint, isNotNull);
    });

    test('shows only the colour temperature without brightness', () {
      expect(summarizeOn(kelvin: 6500).status, 'daylight');
    });

    test('hides the details when off', () {
      final model = summarize(
        lightWith(on: false, connectivity: 'connected', brightness: 72, kelvin: 2700),
        now: now,
      );

      expect(model.status, 'Off');
    });

    test('hides the details when unreachable', () {
      final model = summarize(
        lightWith(on: true, connectivity: 'disconnected', brightness: 72),
        now: now,
      );

      expect(model.status, 'Unreachable');
    });
  });

  group('summarize a motion sensor', () {
    test('takes the name and connectivity from the device', () {
      final model = summarize(motionSensorWith(motion: false, connectivity: 'issues'), now: now);

      expect(model.name, 'Hallway sensor');
      expect(model.connectivity, Connectivity.issues);
    });

    test('shows a running figure when it detects motion', () {
      final model = summarize(motionSensorWith(motion: true, connectivity: 'connected'), now: now);

      expect(model.status, 'Motion');
      expect(model.icon, Icons.directions_run_outlined);
    });

    test('shows a walking figure without motion', () {
      final model = summarize(motionSensorWith(motion: false, connectivity: 'connected'), now: now);

      expect(model.status, 'No motion');
      expect(model.icon, Icons.directions_walk_outlined);
    });

    test('is lit on motion', () {
      expect(
        summarize(motionSensorWith(motion: true, connectivity: 'connected'), now: now).lit,
        isTrue,
      );
    });

    test('is unlit without motion', () {
      expect(
        summarize(motionSensorWith(motion: false, connectivity: 'connected'), now: now).lit,
        isFalse,
      );
    });

    test('is unlit when disconnected, even if motion was last known', () {
      expect(
        summarize(motionSensorWith(motion: true, connectivity: 'disconnected'), now: now).lit,
        isFalse,
      );
    });

    test('is unreachable when disconnected without a reading', () {
      expect(
        summarize(motionSensorWith(connectivity: 'disconnected'), now: now).status,
        'Unreachable',
      );
    });

    test('is unreachable when disconnected, even if it last saw motion', () {
      final model = summarize(
        motionSensorWith(motion: true, connectivity: 'disconnected'),
        now: now,
      );

      expect(model.status, 'Unreachable');
      expect(model.icon, Icons.directions_walk_outlined);
    });

    test('reports connection issues over its last reading', () {
      final model = summarize(motionSensorWith(motion: false, connectivity: 'issues'), now: now);

      expect(model.status, 'Connection issues');
    });
  });

  group('summarize when a motion sensor last changed', () {
    final twoMinutesAgo = now.subtract(const Duration(minutes: 2));

    test('adds how long ago it detected motion', () {
      final sensor = motionSensorWith(
        motion: true,
        connectivity: 'connected',
        lastChanged: twoMinutesAgo,
      );

      expect(summarize(sensor, now: now).status, 'Motion · 2 min ago');
    });

    test('adds how long it has been clear', () {
      final sensor = motionSensorWith(
        motion: false,
        connectivity: 'connected',
        lastChanged: twoMinutesAgo,
      );

      expect(summarize(sensor, now: now).status, 'No motion · 2 min ago');
    });

    test('leaves the time out when it never changed', () {
      final sensor = motionSensorWith(motion: true, connectivity: 'connected');

      expect(summarize(sensor, now: now).status, 'Motion');
    });

    test('leaves the time out without a reading', () {
      final sensor = motionSensorWith(connectivity: 'connected', lastChanged: twoMinutesAgo);

      expect(summarize(sensor, now: now).status, 'No reading');
    });

    test('leaves the time out when unreachable', () {
      final sensor = motionSensorWith(
        motion: true,
        connectivity: 'disconnected',
        lastChanged: twoMinutesAgo,
      );

      expect(summarize(sensor, now: now).status, 'Unreachable');
    });
  });

  group('summarize the battery of a motion sensor', () {
    String statusOf({
      String connectivity = 'connected',
      String? batteryState,
      double? batteryLevel,
    }) => summarize(
      motionSensorWith(
        motion: true,
        connectivity: connectivity,
        batteryState: batteryState,
        batteryLevel: batteryLevel,
      ),
      now: now,
    ).status;

    test('warns about a low battery over the motion reading', () {
      expect(statusOf(batteryState: 'low', batteryLevel: 12), 'Battery low · 12%');
    });

    test('warns about a critical battery', () {
      expect(statusOf(batteryState: 'critical', batteryLevel: 1), 'Battery critical · 1%');
    });

    test('rounds the battery level', () {
      expect(statusOf(batteryState: 'low', batteryLevel: 12.6), 'Battery low · 13%');
    });

    test('leaves the level out when it is unknown', () {
      expect(statusOf(batteryState: 'low'), 'Battery low');
    });

    test('shows the motion reading when the battery is normal', () {
      expect(statusOf(batteryState: 'normal', batteryLevel: 85), 'Motion');
    });

    test('shows the motion reading without a battery state, even at a low level', () {
      expect(statusOf(batteryLevel: 5), 'Motion');
    });

    test('is unreachable over a low battery', () {
      expect(
        statusOf(connectivity: 'disconnected', batteryState: 'low', batteryLevel: 12),
        'Unreachable',
      );
    });

    test('reports connection issues over a low battery', () {
      expect(
        statusOf(connectivity: 'issues', batteryState: 'low', batteryLevel: 12),
        'Connection issues',
      );
    });

    test('keeps showing motion in the icon while warning about the battery', () {
      final sensor = motionSensorWith(motion: true, connectivity: 'connected', batteryState: 'low');

      expect(summarize(sensor, now: now).icon, Icons.directions_run_outlined);
    });
  });

  group('summarize a remote', () {
    final twoMinutesAgo = now.subtract(const Duration(minutes: 2));
    final oneHourAgo = now.subtract(const Duration(hours: 1));

    test('takes the name and connectivity from the device', () {
      final model = summarize(remoteWith(connectivity: 'connected'), now: now);

      expect(model.name, 'Bedroom dimmer');
      expect(model.connectivity, Connectivity.connected);
    });

    test('shows a remote that is never lit', () {
      final model = summarize(
        remoteWith(connectivity: 'connected', buttonsLastChanged: {1: twoMinutesAgo}),
        now: now,
      );

      expect(model.icon, Icons.settings_remote_outlined);
      expect(model.lit, isFalse);
    });

    test('shows when a button was last used', () {
      final remote = remoteWith(connectivity: 'connected', buttonsLastChanged: {1: twoMinutesAgo});

      expect(summarize(remote, now: now).status, 'Used · 2 min ago');
    });

    test('takes the most recently used of its buttons', () {
      final remote = remoteWith(
        connectivity: 'connected',
        buttonsLastChanged: {1: oneHourAgo, 2: twoMinutesAgo, 3: oneHourAgo},
      );

      expect(summarize(remote, now: now).status, 'Used · 2 min ago');
    });

    test('skips buttons that were never used', () {
      final remote = remoteWith(
        connectivity: 'connected',
        buttonsLastChanged: {1: null, 2: oneHourAgo, 3: null},
      );

      expect(summarize(remote, now: now).status, 'Used · 1 hr ago');
    });

    test('is never used when no button was ever used', () {
      final remote = remoteWith(connectivity: 'connected', buttonsLastChanged: {1: null, 2: null});

      expect(summarize(remote, now: now).status, 'Never used');
    });

    test('is never used without buttons', () {
      expect(summarize(remoteWith(connectivity: 'connected'), now: now).status, 'Never used');
    });

    test('warns about a low battery over when it was last used', () {
      final remote = remoteWith(
        connectivity: 'connected',
        batteryState: 'low',
        batteryLevel: 12,
        buttonsLastChanged: {1: twoMinutesAgo},
      );

      expect(summarize(remote, now: now).status, 'Battery low · 12%');
    });

    test('warns about a critical battery without a level', () {
      final remote = remoteWith(connectivity: 'connected', batteryState: 'critical');

      expect(summarize(remote, now: now).status, 'Battery critical');
    });

    test('shows when it was last used while the battery is normal', () {
      final remote = remoteWith(
        connectivity: 'connected',
        batteryState: 'normal',
        batteryLevel: 85,
        buttonsLastChanged: {1: twoMinutesAgo},
      );

      expect(summarize(remote, now: now).status, 'Used · 2 min ago');
    });

    test('is unreachable over a low battery', () {
      final remote = remoteWith(connectivity: 'disconnected', batteryState: 'low');

      expect(summarize(remote, now: now).status, 'Unreachable');
    });

    test('reports connection issues over a low battery', () {
      final remote = remoteWith(connectivity: 'issues', batteryState: 'low');

      expect(summarize(remote, now: now).status, 'Connection issues');
    });
  });

  group('summarize a contact sensor', () {
    final twoMinutesAgo = now.subtract(const Duration(minutes: 2));

    test('takes the name and connectivity from the device', () {
      final model = summarize(
        contactSensorWith(contact: 'closed', connectivity: 'issues'),
        now: now,
      );

      expect(model.name, 'Front door');
      expect(model.connectivity, Connectivity.issues);
    });

    test('shows a door that is lit when open and unlit when closed', () {
      for (final (contact, lit) in [('open', true), ('closed', false)]) {
        final model = summarize(
          contactSensorWith(contact: contact, connectivity: 'connected'),
          now: now,
        );

        expect(model.icon, Icons.door_front_door_outlined, reason: contact);
        expect(model.lit, lit, reason: contact);
      }
    });

    test('is unlit when disconnected, even if last known open', () {
      final model = summarize(
        contactSensorWith(contact: 'open', connectivity: 'disconnected'),
        now: now,
      );

      expect(model.lit, isFalse);
    });

    test('is open', () {
      final sensor = contactSensorWith(contact: 'open', connectivity: 'connected');

      expect(summarize(sensor, now: now).status, 'Open');
    });

    test('is closed', () {
      final sensor = contactSensorWith(contact: 'closed', connectivity: 'connected');

      expect(summarize(sensor, now: now).status, 'Closed');
    });

    test('adds how long it has been open', () {
      final sensor = contactSensorWith(
        contact: 'open',
        connectivity: 'connected',
        lastChanged: twoMinutesAgo,
      );

      expect(summarize(sensor, now: now).status, 'Open · 2 min ago');
    });

    test('adds how long it has been closed', () {
      final sensor = contactSensorWith(
        contact: 'closed',
        connectivity: 'connected',
        lastChanged: twoMinutesAgo,
      );

      expect(summarize(sensor, now: now).status, 'Closed · 2 min ago');
    });

    test('is no reading when it never reported', () {
      final sensor = contactSensorWith(connectivity: 'connected', lastChanged: twoMinutesAgo);

      expect(summarize(sensor, now: now).status, 'No reading');
    });

    test('is unreachable when disconnected, even if last known open', () {
      final sensor = contactSensorWith(
        contact: 'open',
        connectivity: 'disconnected',
        lastChanged: twoMinutesAgo,
      );

      expect(summarize(sensor, now: now).status, 'Unreachable');
    });

    test('reports connection issues over its last reading', () {
      final sensor = contactSensorWith(contact: 'open', connectivity: 'issues');

      expect(summarize(sensor, now: now).status, 'Connection issues');
    });

    test('warns about a low battery over the contact reading', () {
      final sensor = contactSensorWith(
        contact: 'open',
        connectivity: 'connected',
        batteryState: 'low',
        batteryLevel: 12,
      );

      expect(summarize(sensor, now: now).status, 'Battery low · 12%');
    });

    test('shows the contact reading when the battery is normal', () {
      final sensor = contactSensorWith(
        contact: 'closed',
        connectivity: 'connected',
        batteryState: 'normal',
        batteryLevel: 80,
      );

      expect(summarize(sensor, now: now).status, 'Closed');
    });

    test('is unreachable over a low battery', () {
      final sensor = contactSensorWith(connectivity: 'disconnected', batteryState: 'low');

      expect(summarize(sensor, now: now).status, 'Unreachable');
    });
  });

  group('summarize a smart switch', () {
    test('takes the name and connectivity from the device', () {
      final model = summarize(
        smartSwitchWith(connectivity: 'issues', channels: [true]),
        now: now,
      );

      expect(model.name, 'Garden lights');
      expect(model.connectivity, Connectivity.issues);
    });

    test('is on and lit when connected and on', () {
      final model = summarize(
        smartSwitchWith(connectivity: 'connected', channels: [true]),
        now: now,
      );

      expect(model.icon, Icons.toggle_on_outlined);
      expect(model.status, 'On');
      expect(model.lit, isTrue);
    });

    test('is off and unlit when connected and off', () {
      final model = summarize(
        smartSwitchWith(connectivity: 'connected', channels: [false]),
        now: now,
      );

      expect(model.icon, Icons.toggle_off_outlined);
      expect(model.status, 'Off');
      expect(model.lit, isFalse);
    });

    test('is off and unlit without channels', () {
      final model = summarize(smartSwitchWith(connectivity: 'connected'), now: now);

      expect(model.icon, Icons.toggle_off_outlined);
      expect(model.status, 'Off');
      expect(model.lit, isFalse);
    });

    test('is on when all its channels are on', () {
      final model = summarize(
        smartSwitchWith(connectivity: 'connected', channels: [true, true]),
        now: now,
      );

      expect(model.status, 'On');
      expect(model.lit, isTrue);
    });

    test('is off when all its channels are off', () {
      final model = summarize(
        smartSwitchWith(connectivity: 'connected', channels: [false, false]),
        now: now,
      );

      expect(model.status, 'Off');
      expect(model.lit, isFalse);
    });

    test('counts the channels that are on when only some are', () {
      final model = summarize(
        smartSwitchWith(connectivity: 'connected', channels: [false, true, false]),
        now: now,
      );

      expect(model.icon, Icons.toggle_on_outlined);
      expect(model.status, '1 of 3 on');
      expect(model.lit, isTrue);
    });

    test('is unreachable and unlit when disconnected, even if last known on', () {
      final model = summarize(
        smartSwitchWith(connectivity: 'disconnected', channels: [true]),
        now: now,
      );

      expect(model.status, 'Unreachable');
      expect(model.icon, Icons.toggle_off_outlined);
      expect(model.lit, isFalse);
    });

    test('reports connection issues but stays lit when on', () {
      final model = summarize(
        smartSwitchWith(connectivity: 'issues', channels: [true]),
        now: now,
      );

      expect(model.status, 'Connection issues');
      expect(model.lit, isTrue);
    });

    test('shows the on state when connectivity is unknown', () {
      final model = summarize(smartSwitchWith(channels: [true]), now: now);

      expect(model.status, 'On');
      expect(model.lit, isTrue);
    });
  });

  group('summarize a presence sensor', () {
    test('takes the name and connectivity from the device', () {
      final model = summarize(
        presenceSensorWith(connectivity: 'issues', zones: [true]),
        now: now,
      );

      expect(model.name, 'Study presence');
      expect(model.connectivity, Connectivity.issues);
    });

    test('shows the same icon whether occupied or not', () {
      for (final occupied in [true, false]) {
        final model = summarize(
          presenceSensorWith(connectivity: 'connected', zones: [occupied]),
          now: now,
        );

        expect(model.icon, Icons.sensor_occupied_outlined, reason: '$occupied');
      }
    });

    test('shows presence when its zone is occupied', () {
      final model = summarize(
        presenceSensorWith(connectivity: 'connected', zones: [true]),
        now: now,
      );

      expect(model.status, 'Presence');
    });

    test('is lit when any zone is occupied', () {
      final model = summarize(
        presenceSensorWith(connectivity: 'connected', zones: [false, true]),
        now: now,
      );

      expect(model.lit, isTrue);
    });

    test('is unlit when no zone is occupied', () {
      final model = summarize(
        presenceSensorWith(connectivity: 'connected', zones: [false, false]),
        now: now,
      );

      expect(model.lit, isFalse);
    });

    test('is unlit when disconnected, even if last known occupied', () {
      final model = summarize(
        presenceSensorWith(connectivity: 'disconnected', zones: [true]),
        now: now,
      );

      expect(model.lit, isFalse);
    });

    test('shows no presence when its zone is clear', () {
      final model = summarize(
        presenceSensorWith(connectivity: 'connected', zones: [false]),
        now: now,
      );

      expect(model.status, 'No presence');
    });

    test('shows no presence without zones', () {
      final model = summarize(presenceSensorWith(connectivity: 'connected'), now: now);

      expect(model.status, 'No presence');
    });

    test('shows presence when all its zones are occupied', () {
      final model = summarize(
        presenceSensorWith(connectivity: 'connected', zones: [true, true]),
        now: now,
      );

      expect(model.status, 'Presence');
    });

    test('shows no presence when all its zones are clear', () {
      final model = summarize(
        presenceSensorWith(connectivity: 'connected', zones: [false, false]),
        now: now,
      );

      expect(model.status, 'No presence');
    });

    test('counts the occupied zones when only some are', () {
      final model = summarize(
        presenceSensorWith(connectivity: 'connected', zones: [false, true, false]),
        now: now,
      );

      expect(model.status, 'Presence · 1 of 3 zones');
    });

    test('is unreachable when disconnected, even if last known occupied', () {
      final model = summarize(
        presenceSensorWith(connectivity: 'disconnected', zones: [true]),
        now: now,
      );

      expect(model.status, 'Unreachable');
    });

    test('reports connection issues over its last reading', () {
      final model = summarize(
        presenceSensorWith(connectivity: 'issues', zones: [true]),
        now: now,
      );

      expect(model.status, 'Connection issues');
    });

    test('shows presence when connectivity is unknown', () {
      final model = summarize(presenceSensorWith(zones: [true]), now: now);

      expect(model.status, 'Presence');
    });
  });

  group('summarize an unknown device', () {
    test('takes the name and connectivity from the device', () {
      final model = summarize(unknownDeviceWith(connectivity: 'issues'), now: now);

      expect(model.name, 'Garage door');
      expect(model.connectivity, Connectivity.issues);
    });

    test('shows a generic icon and is never lit', () {
      final model = summarize(unknownDeviceWith(connectivity: 'connected'), now: now);

      expect(model.icon, Icons.devices_other_outlined);
      expect(model.lit, isFalse);
    });

    test('shows the product name', () {
      final model = summarize(unknownDeviceWith(connectivity: 'connected'), now: now);

      expect(model.status, 'Garage door opener');
    });

    test('shows the product name when connectivity is unknown', () {
      expect(summarize(unknownDeviceWith(), now: now).status, 'Garage door opener');
    });

    test('is unreachable over the product name', () {
      final model = summarize(unknownDeviceWith(connectivity: 'disconnected'), now: now);

      expect(model.status, 'Unreachable');
    });

    test('reports connection issues over the product name', () {
      final model = summarize(unknownDeviceWith(connectivity: 'issues'), now: now);

      expect(model.status, 'Connection issues');
    });

    test('warns about a low battery over the product name', () {
      final device = unknownDeviceWith(
        connectivity: 'connected',
        batteryState: 'low',
        batteryLevel: 12,
      );

      expect(summarize(device, now: now).status, 'Battery low · 12%');
    });
  });

  test('summarizes every device type', () {
    final devices = {
      for (final device in [
        lightWith(),
        motionSensorWith(),
        remoteWith(),
        contactSensorWith(),
        smartSwitchWith(),
        presenceSensorWith(),
        unknownDeviceWith(),
      ])
        device.type: device,
    };

    expect(devices.keys.toSet(), DeviceType.values.toSet());
    for (final device in devices.values) {
      expect(() => summarize(device, now: now), returnsNormally);
    }
  });
}
