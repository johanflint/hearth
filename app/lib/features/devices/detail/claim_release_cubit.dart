import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:hearth_app/core/device_repository.dart';
import 'package:hearth_app/core/hearth_client.dart';

enum ClaimReleaseStatus { idle, releasing, released, failed, forbidden }

/// Releases the claim of a device. The card hides as soon as the release starts and comes back if
/// it fails. The device itself only changes once the server sends the claimChanged.
class ClaimReleaseCubit extends Cubit<ClaimReleaseStatus> {
  ClaimReleaseCubit(this._repository, {required this.deviceId}) : super(.idle);

  final DeviceRepository _repository;
  final String deviceId;

  Future<void> release() async {
    if (state == .releasing || state == .released) {
      return;
    }

    emit(.releasing);
    try {
      await _repository.releaseClaim(deviceId);
      // The claimChanged usually arrives before the response and removes the card with this cubit
      if (isClosed) {
        return;
      }
      emit(.released);
    } on HearthClientException catch (error, stackTrace) {
      addError(error, stackTrace);
      if (!isClosed) {
        emit(error.statusCode == 403 ? .forbidden : .failed);
      }
    } on Exception catch (error, stackTrace) {
      addError(error, stackTrace);
      if (!isClosed) {
        emit(.failed);
      }
    }
  }
}
