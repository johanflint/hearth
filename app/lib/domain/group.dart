import 'package:flutter/foundation.dart';
import 'package:hearth_app/domain/owner.dart';

@immutable
final class Group {
  const Group({
    required this.id,
    required this.name,
    required this.deviceIds,
    required this.revision,
    required this.owner,
  });

  final String id;
  final String name;
  final Set<String> deviceIds;
  final int revision;
  final Owner owner;
}
