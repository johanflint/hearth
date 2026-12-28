import 'package:hearth_app/domain/claim.dart';
import 'package:logging/logging.dart';

final _log = Logger('hearth.core.claim_json');

Claim? claimFromJson(Object? json) {
  if (json == null) {
    return null;
  }
  final claim = json as Map<String, Object?>;
  return Claim(
    origin: _originFromJson(claim['origin']! as Map<String, Object?>),
    claimedAt: DateTime.parse(claim['claimedAt']! as String),
  );
}

ClaimOrigin _originFromJson(Map<String, Object?> json) => switch (json['type']) {
  'flows' => FlowsClaimOrigin([for (final id in json['flowIds']! as List<Object?>) id! as String]),
  'external' => const ExternalClaimOrigin(),
  final type => _unknownOrigin(type),
};

ClaimOrigin _unknownOrigin(Object? type) {
  _log.warning('Unknown claim origin "$type"');
  return const UnknownClaimOrigin();
}
