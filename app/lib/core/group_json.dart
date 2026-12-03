import 'package:hearth_app/core/owner_json.dart';
import 'package:hearth_app/domain/group.dart';

Group groupFromJson(Map<String, Object?> json) {
  final deviceIds = {for (final id in json['deviceIds']! as List<Object?>) id! as String};

  return Group(
    id: json['id']! as String,
    name: json['name']! as String,
    deviceIds: deviceIds,
    revision: json['revision']! as int,
    owner: ownerFromJson(json['owner']),
  );
}
