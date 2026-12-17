import 'package:material_ui/material_ui.dart';

/// 4-point spacing scale. Use these instead of raw numbers so the rhythm stays consistent.
///
/// Rules of thumb:
/// - [xs]  icon and text pairs
/// - [sm]  a label and the content it names, siblings in a chip row
/// - [md]  items in a list or a stack of cards
/// - [lg]  padding inside a card
/// - [xl]  between sections, and the page's side margin
/// - [xxl] bottom of a scrolling page
abstract final class Spacing {
  static const double xs = 4;
  static const double sm = 8;
  static const double md = 12;
  static const double lg = 16;
  static const double xl = 24;
  static const double xxl = 32;

  static const page = EdgeInsets.fromLTRB(xl, sm, xl, xxl);

  /// Tighter than [xs]; tags sit inside a list tile's subtitle.
  static const tag = EdgeInsets.symmetric(horizontal: 6, vertical: 1);
}

abstract final class Layout {
  /// Keeps lines readable on tablets and desktop.
  static const double contentMaxWidth = 640;
}

abstract final class Radii {
  static const double tag = 4;
  static const double control = 12;
  static const double card = 16;
  static const double cardLarge = 22;
}
