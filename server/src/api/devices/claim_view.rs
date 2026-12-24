use crate::claim_registry::{ClaimOrigin, HeldClaim};
use chrono::{DateTime, Utc};
use serde::Serialize;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ClaimView {
    origin: ClaimOriginView,
    claimed_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
enum ClaimOriginView {
    Flows { flow_ids: Vec<String> },
    External,
}

impl From<HeldClaim> for ClaimView {
    fn from(held_claim: HeldClaim) -> Self {
        let origin = match held_claim.origin {
            ClaimOrigin::Flows(flow_ids) => ClaimOriginView::Flows { flow_ids },
            ClaimOrigin::External => ClaimOriginView::External,
        };
        Self { origin, claimed_at: held_claim.claimed_at }
    }
}
