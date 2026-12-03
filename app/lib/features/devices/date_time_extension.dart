extension TimeAgo on DateTime {
  String timeAgo(DateTime now) {
    final minutes = now.difference(this).inMinutes;
    final days = minutes ~/ (60 * 24);
    return switch (minutes) {
      < 1 => 'just now', // Also covers (negative) clock skew
      < 60 => '$minutes min ago',
      < 60 * 24 => '${minutes ~/ 60} hr ago',
      < 60 * 24 * 2 => '1 day ago',
      < 60 * 24 * 100 => '$days days ago',
      _ => 'long ago',
    };
  }
}
