use crate::domain::{ClaimMode, Device};
use chrono::{DateTime, SecondsFormat, Utc};
use std::collections::HashMap;
use std::fmt;
use std::fmt::Formatter;
use std::sync::RwLock;
use thiserror::Error;
use tokio::sync::broadcast;

#[derive(PartialEq, Debug)]
pub struct Claim {
    pub mode: ClaimMode,
    pub origin: ClaimOrigin,
}

#[derive(Clone, PartialEq, Debug)]
pub enum ClaimOrigin {
    // Sorted ids of the flows that agreed on the claim
    Flows(Vec<String>),
    // A change made outside Hearth
    External,
}

#[derive(Clone, PartialEq, Debug)]
pub struct ClaimChange {
    pub device_id: String,
    pub claim: Option<HeldClaim>, // None means released
}

#[derive(Clone, PartialEq, Debug)]
pub struct HeldClaim {
    pub origin: ClaimOrigin,
    pub claimed_at: DateTime<Utc>,
}

#[derive(Debug, PartialEq, Error)]
pub enum AuthorizeError {
    #[error("claimed by {0}")]
    Claimed(HeldClaim),
    #[error(transparent)]
    NotClaimable(#[from] NotClaimable),
}

#[derive(Debug, PartialEq, Error)]
#[error("device is not claimable")]
pub struct NotClaimable;

pub(crate) const CHANGES_CAPACITY: usize = 64;

#[derive(Debug)]
pub struct ClaimRegistry {
    claims: RwLock<HashMap<String, HeldClaim>>,
    changes: broadcast::Sender<ClaimChange>,
}

impl Default for ClaimRegistry {
    fn default() -> Self {
        Self { claims: RwLock::default(), changes: broadcast::channel(CHANGES_CAPACITY).0 }
    }
}

impl ClaimRegistry {
    pub fn claim(&self, device: &Device, origin: ClaimOrigin) -> Result<(), NotClaimable> {
        ensure_claimable(device)?;
        let mut claims = self.claims.write().unwrap();
        if claims.get(&device.id).is_some_and(|held| held.origin == origin) {
            return Ok(()); // Already held, keep the original claimed_at
        }

        let held = HeldClaim { origin, claimed_at: Utc::now() };
        claims.insert(device.id.clone(), held.clone());
        // Sent under the lock, so subscribers see the changes in the order they were made
        let _ = self.changes.send(ClaimChange { device_id: device.id.clone(), claim: Some(held) });
        Ok(())
    }

    pub fn release(&self, device: &Device) -> Result<(), NotClaimable> {
        ensure_claimable(device)?;
        let mut claims = self.claims.write().unwrap();
        if claims.remove(&device.id).is_some() {
            let _ = self.changes.send(ClaimChange { device_id: device.id.clone(), claim: None });
        }
        Ok(())
    }

    pub fn claimed_by(&self, device_id: &str) -> Option<HeldClaim> {
        self.claims.read().unwrap().get(device_id).cloned()
    }

    /// The claims of all devices, read at once so they are consistent with each other
    pub fn claims(&self) -> HashMap<String, HeldClaim> {
        self.claims.read().unwrap().clone()
    }

    /// Applies the claim intent. Ok means writes may be sent, Err means they may not.
    pub fn authorize(&self, device: &Device, claim: Option<Claim>) -> Result<(), AuthorizeError> {
        match claim {
            Some(Claim { mode: ClaimMode::Claim, origin }) => Ok(self.claim(device, origin)?),
            Some(Claim { mode: ClaimMode::Release, .. }) => Ok(self.release(device)?),
            None => match self.claimed_by(&device.id) {
                Some(origin) => Err(AuthorizeError::Claimed(origin)),
                None => Ok(()),
            },
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<ClaimChange> {
        self.changes.subscribe()
    }
}

fn ensure_claimable(device: &Device) -> Result<(), NotClaimable> {
    device.claimable.then_some(()).ok_or(NotClaimable)
}

impl fmt::Display for ClaimOrigin {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            ClaimOrigin::Flows(flow_ids) => {
                let noun = if flow_ids.len() == 1 { "flow" } else { "flows" };
                let flow_ids: Vec<String> = flow_ids.iter().map(|id| format!("'{id}'")).collect();
                write!(f, "{} {}", noun, flow_ids.join(", "))
            }
            ClaimOrigin::External => write!(f, "an external change"),
        }
    }
}

impl fmt::Display for HeldClaim {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{} since {}", self.origin, self.claimed_at.to_rfc3339_opts(SecondsFormat::Secs, true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::DeviceBuilder;
    use chrono::{TimeDelta, TimeZone};
    use rstest::rstest;
    use tokio::sync::broadcast::error::TryRecvError;

    const DEVICE_ID: &str = "device_id";
    const DEVICE2_ID: &str = "device2_id";

    fn device(device_id: &str) -> Device {
        DeviceBuilder::new(device_id).build()
    }

    fn unclaimable_device(device_id: &str) -> Device {
        Device { claimable: false, ..device(device_id) }
    }

    fn flows(flow_ids: &[&str]) -> ClaimOrigin {
        ClaimOrigin::Flows(flow_ids.iter().map(|id| id.to_string()).collect())
    }

    fn claim_intent(mode: ClaimMode, flow_ids: &[&str]) -> Claim {
        Claim { mode, origin: flows(flow_ids) }
    }

    #[rstest]
    #[case::unclaimed_without_claim(false, None, true, false)]
    #[case::claimed_without_claim(true, None, false, true)]
    #[case::unclaimed_claim(false, Some(ClaimMode::Claim), true, true)]
    #[case::claimed_claim(true, Some(ClaimMode::Claim), true, true)]
    #[case::unclaimed_release(false, Some(ClaimMode::Release), true, false)]
    #[case::claimed_release(true, Some(ClaimMode::Release), true, false)]
    fn authorize(
        #[case] claimed: bool,
        #[case] mode: Option<ClaimMode>,
        #[case] expected_authorized: bool,
        #[case] expected_claimed: bool,
    ) {
        let registry = ClaimRegistry::default();
        let device = device(DEVICE_ID);
        if claimed {
            registry.claim(&device, flows(&["flow"])).unwrap();
        }
        assert_eq!(
            registry.authorize(&device, mode.map(|mode| claim_intent(mode, &["flow"]))).is_ok(),
            expected_authorized
        );
        assert_eq!(registry.claimed_by(DEVICE_ID).is_some(), expected_claimed);
    }

    #[test]
    fn claims_returns_the_claims_of_all_devices() {
        let registry = ClaimRegistry::default();
        registry.claim(&device(DEVICE_ID), flows(&["flow"])).unwrap();
        registry.claim(&device(DEVICE2_ID), ClaimOrigin::External).unwrap();

        let origins: HashMap<_, _> =
            registry.claims().into_iter().map(|(device_id, held_claim)| (device_id, held_claim.origin)).collect();

        assert_eq!(
            origins,
            HashMap::from([(DEVICE_ID.to_string(), flows(&["flow"])), (DEVICE2_ID.to_string(), ClaimOrigin::External)])
        );
    }

    #[test]
    fn authorize_claims_per_device() {
        let registry = ClaimRegistry::default();
        registry.claim(&device(DEVICE_ID), flows(&["flow"])).unwrap();

        assert_eq!(registry.authorize(&device(DEVICE2_ID), None), Ok(()));
        assert_eq!(blocking_origin(registry.authorize(&device(DEVICE_ID), None)), Some(flows(&["flow"])));
    }

    #[test]
    fn authorize_returns_the_origin_of_the_blocking_claim() {
        let registry = ClaimRegistry::default();
        registry.claim(&device(DEVICE_ID), flows(&["dinner", "movie"])).unwrap();

        assert_eq!(blocking_origin(registry.authorize(&device(DEVICE_ID), None)), Some(flows(&["dinner", "movie"])));
    }

    #[test]
    fn authorize_a_new_claim_replaces_the_origin() {
        let registry = ClaimRegistry::default();
        let device = device(DEVICE_ID);
        registry.authorize(&device, Some(claim_intent(ClaimMode::Claim, &["dinner"]))).unwrap();
        registry.authorize(&device, Some(claim_intent(ClaimMode::Claim, &["movie"]))).unwrap();

        assert_eq!(registry.claimed_by(DEVICE_ID).map(|held_claim| held_claim.origin), Some(flows(&["movie"])));
    }

    #[rstest]
    #[case::claim(ClaimMode::Claim)]
    #[case::release(ClaimMode::Release)]
    fn authorize_rejects_a_claim_intent_for_a_device_that_is_not_claimable(#[case] mode: ClaimMode) {
        let registry = ClaimRegistry::default();

        assert_eq!(
            registry.authorize(&unclaimable_device(DEVICE_ID), Some(claim_intent(mode, &["flow"]))),
            Err(AuthorizeError::NotClaimable(NotClaimable))
        );
        assert_eq!(registry.claimed_by(DEVICE_ID), None);
    }

    #[test]
    fn authorize_without_claim_allows_writes_to_a_device_that_is_not_claimable() {
        let registry = ClaimRegistry::default();

        assert_eq!(registry.authorize(&unclaimable_device(DEVICE_ID), None), Ok(()));
    }

    #[test]
    fn claim_registers_the_origin_and_release_removes_it() {
        let registry = ClaimRegistry::default();
        let device = device(DEVICE_ID);

        registry.claim(&device, ClaimOrigin::External).unwrap();
        assert_eq!(registry.claimed_by(DEVICE_ID).map(|held_claim| held_claim.origin), Some(ClaimOrigin::External));

        registry.release(&device).unwrap();
        assert_eq!(registry.claimed_by(DEVICE_ID), None);
    }

    #[test]
    fn claim_and_release_reject_a_device_that_is_not_claimable() {
        let registry = ClaimRegistry::default();
        let device = unclaimable_device(DEVICE_ID);

        assert_eq!(registry.claim(&device, ClaimOrigin::External), Err(NotClaimable));
        assert_eq!(registry.release(&device), Err(NotClaimable));
        assert_eq!(registry.claimed_by(DEVICE_ID), None);
    }

    #[test]
    fn claim_sends_the_new_claim() {
        let registry = ClaimRegistry::default();
        let mut rx = registry.subscribe();

        registry.claim(&device(DEVICE_ID), ClaimOrigin::External).unwrap();

        let change = rx.try_recv().unwrap();
        assert_eq!(change.device_id, DEVICE_ID);
        assert_eq!(change.claim, registry.claimed_by(DEVICE_ID));
        assert_eq!(rx.try_recv(), Err(TryRecvError::Empty));
    }

    #[test]
    fn claim_by_the_same_origin_sends_nothing_and_keeps_when_it_was_claimed() {
        let registry = ClaimRegistry::default();
        let device = device(DEVICE_ID);
        registry.claim(&device, ClaimOrigin::External).unwrap();
        let held_claim = registry.claimed_by(DEVICE_ID);
        let mut rx = registry.subscribe();

        registry.claim(&device, ClaimOrigin::External).unwrap();

        assert_eq!(rx.try_recv(), Err(TryRecvError::Empty));
        assert_eq!(registry.claimed_by(DEVICE_ID), held_claim);
    }

    #[test]
    fn claim_by_another_origin_sends_the_new_claim() {
        let registry = ClaimRegistry::default();
        let device = device(DEVICE_ID);
        registry.claim(&device, ClaimOrigin::External).unwrap();
        let mut rx = registry.subscribe();

        registry.claim(&device, flows(&["flow"])).unwrap();

        let change = rx.try_recv().unwrap();
        assert_eq!(change.claim.map(|held_claim| held_claim.origin), Some(flows(&["flow"])));
    }

    #[test]
    fn release_sends_that_the_claim_is_released() {
        let registry = ClaimRegistry::default();
        let device = device(DEVICE_ID);
        registry.claim(&device, ClaimOrigin::External).unwrap();
        let mut rx = registry.subscribe();

        registry.release(&device).unwrap();

        assert_eq!(rx.try_recv(), Ok(ClaimChange { device_id: DEVICE_ID.to_string(), claim: None }));
    }

    #[test]
    fn release_of_an_unclaimed_device_sends_nothing() {
        let registry = ClaimRegistry::default();
        let mut rx = registry.subscribe();

        registry.release(&device(DEVICE_ID)).unwrap();

        assert_eq!(rx.try_recv(), Err(TryRecvError::Empty));
    }

    #[test]
    fn claim_and_release_of_a_device_that_is_not_claimable_send_nothing() {
        let registry = ClaimRegistry::default();
        let device = unclaimable_device(DEVICE_ID);
        let mut rx = registry.subscribe();

        let _ = registry.claim(&device, ClaimOrigin::External);
        let _ = registry.release(&device);

        assert_eq!(rx.try_recv(), Err(TryRecvError::Empty));
    }

    #[test]
    fn authorize_sends_the_changes_of_a_claim_intent() {
        let registry = ClaimRegistry::default();
        let device = device(DEVICE_ID);
        let mut rx = registry.subscribe();

        registry.authorize(&device, Some(claim_intent(ClaimMode::Claim, &["flow"]))).unwrap();
        registry.authorize(&device, Some(claim_intent(ClaimMode::Release, &["flow"]))).unwrap();

        assert!(rx.try_recv().unwrap().claim.is_some());
        assert_eq!(rx.try_recv().unwrap().claim, None);
    }

    #[rstest]
    #[case::single_flow(flows(&["dinner"]), "flow 'dinner'")]
    #[case::multiple_flows(flows(&["dinner", "movie"]), "flows 'dinner', 'movie'")]
    #[case::external(ClaimOrigin::External, "an external change")]
    fn claim_origin_display(#[case] origin: ClaimOrigin, #[case] expected: &str) {
        assert_eq!(origin.to_string(), expected);
    }

    #[test]
    fn held_claim_display_adds_when_it_was_claimed() {
        let claimed_at = Utc.with_ymd_and_hms(2026, 12, 24, 14, 9, 12).unwrap() + TimeDelta::milliseconds(345);
        let held_claim = HeldClaim { origin: ClaimOrigin::External, claimed_at };

        assert_eq!(held_claim.to_string(), "an external change since 2026-12-24T14:09:12Z");
    }

    fn blocking_origin(result: Result<(), AuthorizeError>) -> Option<ClaimOrigin> {
        match result {
            Err(AuthorizeError::Claimed(held_claim)) => Some(held_claim.origin),
            _ => None,
        }
    }
}
