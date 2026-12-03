import 'package:hearth_app/core/hearth_client.dart';
import 'package:hearth_app/domain/group.dart';

class GroupRepository {
  const GroupRepository(this._client);

  final HearthClient _client;

  Future<List<Group>> groups() => _client.groups();
}
