import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/domain/device.dart';
import 'package:hearth_app/domain/property.dart';
import 'package:hearth_app/features/devices/device_tile.dart';
import 'package:hearth_app/theme/hearth_colors.dart';
import 'package:hearth_app/theme/hearth_theme.dart';
import 'package:material_ui/material_ui.dart';

Device lightWith({String? connectivity}) => Device(
  id: 'light-1',
  type: .light,
  manufacturer: 'Signify',
  modelId: 'LCA001',
  productName: 'Hue color lamp',
  name: 'OmniGlow',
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
  },
);

void main() {
  group('DeviceTile connectivity dot', () {
    final theme = hearthTheme(.light);
    final colors = theme.extension<HearthColors>()!;

    Future<BoxDecoration> pumpDot(WidgetTester tester, Device device) async {
      await tester.pumpWidget(
        MaterialApp(
          theme: theme,
          home: Scaffold(body: DeviceTile(device)),
        ),
      );

      final dot = tester.widget<DecoratedBox>(
        find.byWidgetPredicate(
          (widget) =>
              widget is DecoratedBox &&
              widget.decoration is BoxDecoration &&
              (widget.decoration as BoxDecoration).shape == BoxShape.circle,
        ),
      );
      return dot.decoration as BoxDecoration;
    }

    testWidgets('is filled with success when connected', (tester) async {
      final dot = await pumpDot(tester, lightWith(connectivity: 'connected'));

      expect(dot.color, colors.success);
      expect(dot.border, isNull);
    });

    testWidgets('is filled with warning when there are issues', (tester) async {
      final dot = await pumpDot(tester, lightWith(connectivity: 'issues'));

      expect(dot.color, colors.warning);
      expect(dot.border, isNull);
    });

    testWidgets('is filled with error when disconnected', (tester) async {
      final dot = await pumpDot(tester, lightWith(connectivity: 'disconnected'));

      expect(dot.color, theme.colorScheme.error);
      expect(dot.border, isNull);
    });

    testWidgets('is an outline when connectivity is unknown', (tester) async {
      final dot = await pumpDot(tester, lightWith());

      expect(dot.color, isNull);
      expect(dot.border, Border.all(color: theme.colorScheme.outline, width: 1.5));
    });
  });
}
