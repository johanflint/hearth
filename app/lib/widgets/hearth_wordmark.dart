import 'package:material_ui/material_ui.dart';

class HearthWordmark extends StatelessWidget {
  const HearthWordmark({super.key});

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Row(
      mainAxisSize: .min,
      children: [
        CustomPaint(size: const Size(18, 22), painter: _FlamePainter(theme.colorScheme.primary)),
        const SizedBox(width: 8),
        // The font is Young Serif: never add bold weight as the font lacks support for it
        Text('hearth', style: theme.textTheme.titleLarge),
      ],
    );
  }
}

class _FlamePainter extends CustomPainter {
  const _FlamePainter(this.color);

  final Color color;

  // To be drawn in a 18x22 box
  static final _flame = Path()
    ..moveTo(9, 0)
    ..cubicTo(10, 4, 15, 7, 15, 13)
    ..arcToPoint(const Offset(3, 13), radius: const Radius.circular(6))
    ..cubicTo(3, 11, 4, 9.5, 5, 8.5)
    ..cubicTo(5.2, 10, 6, 11, 7, 11.3)
    ..cubicTo(6.5, 8, 7, 4, 9, 0)
    ..close();

  @override
  void paint(Canvas canvas, Size size) {
    canvas.scale(size.width / 18, size.height / 22);
    canvas.drawPath(_flame, Paint()..color = color);
  }

  @override
  bool shouldRepaint(covariant _FlamePainter oldDelegate) => oldDelegate.color != color;
}
