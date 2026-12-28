import 'package:flutter/foundation.dart';

/// Who controls a claimable device, so Hearth leaves it alone until the claim is released.
@immutable
class Claim {
  const Claim({required this.origin, required this.claimedAt});

  final ClaimOrigin origin;
  final DateTime claimedAt;
}

@immutable
sealed class ClaimOrigin {
  const ClaimOrigin();
}

final class FlowsClaimOrigin extends ClaimOrigin {
  const FlowsClaimOrigin(this.flowIds);

  final List<String> flowIds;
}

/// Changed outside Hearth, like with a physical switch or another app.
final class ExternalClaimOrigin extends ClaimOrigin {
  const ExternalClaimOrigin();
}

/// An origin added by a newer server.
final class UnknownClaimOrigin extends ClaimOrigin {
  const UnknownClaimOrigin();
}
