import 'package:hearth_app/domain/owner.dart';
import 'package:logging/logging.dart';

final _log = Logger('hearth.core.owner_json');

Owner ownerFromJson(Object? wireName) => switch (wireName) {
  'hearth' => .hearth,
  'integration' => .integration,
  _ => _unknownOwner(wireName),
};

Owner _unknownOwner(Object? wireName) {
  _log.warning('Unknown owner "$wireName"');
  // Integration is safe as it's read-only for the user
  return .integration;
}
