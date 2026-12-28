import 'package:flutter_test/flutter_test.dart';
import 'package:hearth_app/domain/claim.dart';
import 'package:hearth_app/features/devices/claim_extension.dart';

void main() {
  group('ClaimOrigin.label', () {
    test('names a single flow', () {
      expect(const FlowsClaimOrigin(['flow-1']).label, '1 flow');
    });

    test('counts several flows', () {
      expect(const FlowsClaimOrigin(['flow-1', 'flow-2']).label, '2 flows');
    });

    test('calls an external change manual', () {
      expect(const ExternalClaimOrigin().label, 'Manual');
    });

    test('names an origin of a newer server unknown', () {
      expect(const UnknownClaimOrigin().label, 'Unknown');
    });
  });
}
