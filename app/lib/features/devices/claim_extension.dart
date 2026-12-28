import 'package:hearth_app/domain/claim.dart';

extension ClaimOriginLabel on ClaimOrigin {
  String get label => switch (this) {
    FlowsClaimOrigin(flowIds: [_]) => '1 flow',
    FlowsClaimOrigin(:final flowIds) => '${flowIds.length} flows',
    ExternalClaimOrigin() => 'Manual',
    UnknownClaimOrigin() => 'Unknown',
  };
}
