import 'package:hearth_app/theme/dimensions.dart';
import 'package:hearth_app/theme/hearth_colors.dart';
import 'package:material_ui/material_ui.dart';

const _sans = 'Figtree';
const _serif = 'YoungSerif';
const _tabularFigures = [FontFeature.tabularFigures()];

ThemeData hearthTheme(Brightness brightness) {
  final dark = brightness == Brightness.dark;

  final scheme = dark
      ? const ColorScheme(
          brightness: Brightness.dark,
          primary: Color(0xFFF28C45),
          onPrimary: Color(0xFF1A0F07),
          secondary: Color(0xFF8FB6E3),
          onSecondary: Color(0xFF16120F),
          error: Color(0xFFEE7488),
          onError: Color(0xFF16120F),
          surface: Color(0xFF16120F),
          onSurface: Color(0xFFF5EDE2),
          onSurfaceVariant: Color(0xFFB8AA98),
          outline: Color(0xFF857868),
          surfaceContainer: Color(0xFF201A15),
          surfaceContainerHigh: Color(0xFF2B231C),
          outlineVariant: Color(0xFF3A3128),
          primaryContainer: Color(0xFF5A2E10),
          onPrimaryContainer: Color(0xFFFFDCC4),
          secondaryContainer: Color(0xFF2A3A4F),
          onSecondaryContainer: Color(0xFFD6E4F5),
          surfaceTint: Colors.transparent,
        )
      : const ColorScheme(
          brightness: Brightness.light,
          primary: Color(0xFFA8440E),
          onPrimary: Color(0xFFFFFFFF),
          secondary: Color(0xFF2F6AA8),
          onSecondary: Color(0xFFFFFFFF),
          error: Color(0xFFB83A52),
          onError: Color(0xFFFFFFFF),
          surface: Color(0xFFF7F2EA),
          onSurface: Color(0xFF2B2119),
          onSurfaceVariant: Color(0xFF6A5B4C),
          outline: Color(0xFF857463),
          surfaceContainer: Color(0xFFFFFCF7),
          surfaceContainerHigh: Color(0xFFEEE6DA),
          outlineVariant: Color(0xFFE2D8C8),
          primaryContainer: Color(0xFFF8DCC8),
          onPrimaryContainer: Color(0xFF5C2406),
          secondaryContainer: Color(0xFFD9E6F5),
          onSecondaryContainer: Color(0xFF1B3F66),
          surfaceTint: Colors.transparent,
        );

  final hearthColors = dark
      ? HearthColors.fromScheme(
          scheme,
          emberGlow: scheme.primary.withValues(alpha: 0.2),
          success: const Color(0xFF9EC28B),
          warning: const Color(0xFFE6BC4F),
        )
      : HearthColors.fromScheme(
          scheme,
          // Not derived from `primary`: the light ember (#A8440E) is darkened to reach AA contrast
          // as text. The glow is decoration, so it uses a lighter orange that reads as warm light.
          emberGlow: const Color(0xFFD66E28).withValues(alpha: 0.17),
          success: const Color(0xFF38702F),
          warning: const Color(0xFF7F5A05),
        );

  final base = ThemeData(brightness: brightness).textTheme.apply(fontFamily: _sans);
  final sans = base.apply(bodyColor: scheme.onSurface, displayColor: scheme.onSurface);
  TextStyle? tabular(TextStyle? style) => style?.copyWith(fontFeatures: _tabularFigures);
  final text = sans.copyWith(
    titleMedium: tabular(sans.titleMedium),
    titleSmall: tabular(sans.titleSmall),
    bodyLarge: tabular(sans.bodyLarge),
    bodyMedium: tabular(sans.bodyMedium),
    bodySmall: tabular(sans.bodySmall),
    labelLarge: tabular(sans.labelLarge)?.copyWith(fontWeight: FontWeight.w600),
    labelMedium: tabular(sans.labelMedium),
    labelSmall: tabular(sans.labelSmall),
  );

  final buttonShape = RoundedRectangleBorder(borderRadius: BorderRadius.circular(Radii.control));
  const buttonPadding = EdgeInsets.symmetric(horizontal: 16, vertical: 10);
  // Material's 12% / 38% disabled convention, from the warm onSurface so it isn't grey
  final disabledFill = scheme.onSurface.withValues(alpha: 0.12);
  final disabledContent = scheme.onSurface.withValues(alpha: 0.38);

  final inputShape = OutlineInputBorder(
    borderRadius: BorderRadius.circular(Radii.control),
    borderSide: BorderSide.none,
  );

  return ThemeData(
    useMaterial3: true,
    brightness: brightness,
    colorScheme: scheme,
    scaffoldBackgroundColor: scheme.surface,
    fontFamily: _sans,
    textTheme: text.copyWith(
      displaySmall: text.displaySmall?.copyWith(fontFamily: _serif),
      headlineLarge: text.headlineLarge?.copyWith(fontFamily: _serif),
      headlineMedium: text.headlineMedium?.copyWith(fontFamily: _serif),
      titleLarge: text.titleLarge?.copyWith(fontFamily: _serif),
    ),
    cardTheme: CardThemeData(
      color: scheme.surfaceContainer,
      elevation: 0,
      margin: EdgeInsets.zero,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(Radii.card),
        side: BorderSide(color: scheme.outlineVariant),
      ),
    ),
    chipTheme: ChipThemeData(
      backgroundColor: scheme.surfaceContainerHigh,
      selectedColor: scheme.primary,
      labelStyle: text.labelLarge?.copyWith(fontSize: 14, fontWeight: FontWeight.w500),
      secondaryLabelStyle: text.labelLarge?.copyWith(fontSize: 14, color: scheme.onPrimary),
      showCheckmark: false,
      side: BorderSide.none,
      shape: const StadiumBorder(),
      padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 8),
      elevation: 0,
      pressElevation: 0,
      surfaceTintColor: Colors.transparent,
    ),
    inputDecorationTheme: InputDecorationThemeData(
      filled: true,
      fillColor: scheme.surfaceContainerHigh,
      isDense: true,
      contentPadding: const EdgeInsets.symmetric(horizontal: Spacing.lg, vertical: Spacing.sm),
      hintStyle: text.bodyLarge?.copyWith(color: scheme.onSurfaceVariant),
      prefixIconColor: scheme.onSurfaceVariant,
      // Material's default is 48x48 with the icon centered; the icon's own padding sets the gaps
      prefixIconConstraints: const BoxConstraints(minHeight: 40),
      border: inputShape,
      // Without a border, focus would be invisible
      focusedBorder: inputShape.copyWith(borderSide: BorderSide(color: scheme.primary, width: 1.5)),
    ),
    dividerTheme: DividerThemeData(color: scheme.outlineVariant, space: 1, thickness: 1),
    // Primary action: ember fill
    filledButtonTheme: FilledButtonThemeData(
      style: FilledButton.styleFrom(
        shape: buttonShape,
        padding: buttonPadding,
        disabledBackgroundColor: disabledFill,
        disabledForegroundColor: disabledContent,
      ),
    ),
    // Secondary action: raised surface, normal text colour
    elevatedButtonTheme: ElevatedButtonThemeData(
      style: ElevatedButton.styleFrom(
        backgroundColor: scheme.surfaceContainerHigh,
        foregroundColor: scheme.onSurface,
        disabledBackgroundColor: disabledFill,
        disabledForegroundColor: disabledContent,
        elevation: 0,
        shape: buttonShape,
        padding: buttonPadding,
      ),
    ),
    extensions: [hearthColors],
  );
}
