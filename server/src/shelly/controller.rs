use crate::domain::property::{BooleanProperty, Property, PropertyType};
use crate::domain::{Command, CommandFailure, Controller, Device, DeviceType, DispatchId, FailureReason, Value};
use crate::flow_engine::property_command::ResolvedPropertyCommand;
use crate::metrics::Metric;
use crate::shelly::device_address::DeviceAddress;
use crate::shelly::pending_writes::PendingWrites;
use crate::shelly::prober::ProbedDeviceMap;
use async_trait::async_trait;
use metrics::counter;
use reqwest::Client;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::watch::Receiver as WatchReceiver;
use tracing::{info, instrument, warn};

pub const CONTROLLER_ID: &str = "shelly";

#[derive(Debug)]
pub struct ShellyController {
    client: Client,
    probed_rx: WatchReceiver<ProbedDeviceMap>,
    pending_writes: Arc<PendingWrites>,
}

#[async_trait]
impl Controller for ShellyController {
    fn id(&self) -> &'static str {
        CONTROLLER_ID
    }

    #[instrument(skip_all)]
    async fn execute(&self, dispatch_id: DispatchId, command: Command) -> Result<(), Vec<CommandFailure>> {
        match command {
            Command::ControlDevice { device, property } => {
                if device.r#type == DeviceType::Switch {
                    self.control_device_switch(device, property, dispatch_id).await
                } else {
                    Ok(())
                }
            }
            Command::ControlGroup { .. } => Ok(()), // Doesn't exist for Shelly's
            Command::ControlZone { .. } => Ok(()),  // Doesn't exist for Shelly's
        }
    }
}

impl ShellyController {
    pub fn new(client: Client, probed_rx: WatchReceiver<ProbedDeviceMap>, pending_writes: Arc<PendingWrites>) -> Self {
        Self { client, probed_rx, pending_writes }
    }

    async fn control_device_switch(
        &self,
        device: Arc<Device>,
        property: Arc<HashMap<String, ResolvedPropertyCommand>>,
        dispatch_id: DispatchId,
    ) -> Result<(), Vec<CommandFailure>> {
        let Some(probed_device) = self.probed_rx.borrow().get(&device.id).cloned() else {
            warn!(device_id = device.id, "⚠️ Device is not found");
            return Err(vec![CommandFailure {
                device_id: device.id.clone(),
                reason: FailureReason::Unreachable,
                detail: "device was not found on the network".to_string(),
            }]);
        };

        let mut failures = Vec::new();
        for (name, command) in property.iter() {
            let Value::Boolean(on) = command.value else {
                continue;
            };

            let Some(switch_id) = device
                .get_property::<BooleanProperty>(name)
                .filter(|p| p.property_type() == PropertyType::On)
                .and_then(|p| p.external_id())
                .and_then(|id| id.strip_prefix("switch:"))
                .and_then(|id| id.parse::<u32>().ok())
            else {
                warn!(
                    device_id = device.id,
                    "⚠️ Property '{name}' on switch '{}' is not a switchable component", device.id
                );
                continue;
            };

            self.pending_writes.record(dispatch_id, &device.id, switch_id, on, Instant::now());
            if let Err(failure) = self.send_request(&device, &probed_device.address, switch_id, on).await {
                failures.push(failure);
            }
        }
        if failures.is_empty() { Ok(()) } else { Err(failures) }
    }

    async fn send_request(
        &self,
        device: &Device,
        address: &DeviceAddress,
        switch_id: u32,
        on: bool,
    ) -> Result<(), CommandFailure> {
        let on_text = if on { "on" } else { "off" };
        info!(device_id = device.id, "🟢 Turn {} switch '{}'", on_text, device.name);

        let request_result = self
            .client
            .post(format!("http://{address}/rpc/Switch.Set"))
            .json(&SwitchSetRequest { id: switch_id, on })
            .send()
            .await;

        let response = match request_result {
            Ok(response) => response,
            Err(e) => {
                counter_command_dispatches("failure", "n/a".to_string());
                warn!(device_id = device.id, "⚠️ Unable to control the switch: {:?}", e);
                return Err(CommandFailure {
                    device_id: device.id.clone(),
                    reason: if e.is_timeout() { FailureReason::Timeout } else { FailureReason::Unreachable },
                    detail: e.to_string(),
                });
            }
        };

        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        if status.is_success() {
            counter_command_dispatches("success", "n/a".to_string());
            return Ok(());
        }

        counter_command_dispatches("failure", status.as_u16().to_string());
        warn!(device_id = device.id, status_code = %status, "⚠️ Unable to control the switch, request failed: {:?}", body);
        Err(CommandFailure {
            device_id: device.id.clone(),
            reason: FailureReason::Rejected,
            detail: format!("{status}: {body}"),
        })
    }
}

fn counter_command_dispatches(result: &'static str, status: String) {
    counter!(Metric::DeviceCommandDispatches.name(), "system" => "shelly", "result" => result, "status" => status)
        .increment(1);
}

#[derive(Debug, Serialize)]
struct SwitchSetRequest {
    id: u32,
    on: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shelly::map_shelly::map_shelly;
    use crate::shelly::test_support::{PLUS_1_ID, device_address, probed_device, switch_component};
    use chrono::Utc;
    use mockito::{Matcher, Mock, ServerGuard};
    use serde_json::json;
    use tokio::sync::watch;

    #[tokio::test]
    async fn execute_turns_the_switch_on() {
        let mut server = mockito::Server::new_async().await;
        let mock = switch_set_mock(&mut server, Matcher::Json(json!({"id": 0, "on": true})), 1).await;
        let controller = controller(&server, 0);

        let result = controller
            .execute(DispatchId::new(), control_device(switch_device(0), "switch0", Value::Boolean(true)))
            .await;

        mock.assert_async().await;
        assert_eq!(result, Ok(()));
    }

    #[tokio::test]
    async fn execute_turns_the_switch_off() {
        let mut server = mockito::Server::new_async().await;
        let mock = switch_set_mock(&mut server, Matcher::Json(json!({"id": 0, "on": false})), 1).await;
        let controller = controller(&server, 0);

        let result = controller
            .execute(DispatchId::new(), control_device(switch_device(0), "switch0", Value::Boolean(false)))
            .await;
        assert_eq!(result, Ok(()));

        mock.assert_async().await;
    }

    #[tokio::test]
    async fn execute_uses_the_component_id_of_the_switch() {
        let mut server = mockito::Server::new_async().await;
        let mock = switch_set_mock(&mut server, Matcher::Json(json!({"id": 1, "on": true})), 1).await;
        let controller = controller(&server, 1);

        let result = controller
            .execute(DispatchId::new(), control_device(switch_device(1), "switch1", Value::Boolean(true)))
            .await;
        assert_eq!(result, Ok(()));

        mock.assert_async().await;
    }

    #[tokio::test]
    async fn execute_returns_a_failure_for_a_failing_request() {
        let body = r#"{"code":-103,"message":"Invalid argument 'id'!"}"#;
        let mut server = mockito::Server::new_async().await;
        let mock =
            server.mock("POST", "/rpc/Switch.Set").with_status(500).with_body(body).expect(1).create_async().await;
        let controller = controller(&server, 0);
        let device = switch_device(0);
        let device_id = device.id.clone();

        let result =
            controller.execute(DispatchId::new(), control_device(device, "switch0", Value::Boolean(true))).await;

        mock.assert_async().await;
        assert_eq!(
            result,
            Err(vec![CommandFailure {
                device_id,
                reason: FailureReason::Rejected,
                detail: format!("500 Internal Server Error: {body}"),
            }])
        );
    }

    #[tokio::test]
    async fn execute_returns_an_unreachable_failure_without_a_request_for_a_device_that_was_not_probed() {
        let mut server = mockito::Server::new_async().await;
        let mock = switch_set_mock(&mut server, Matcher::Any, 0).await;
        let controller = ShellyController::new(
            Client::new(),
            watch::channel(Arc::new(HashMap::new())).1,
            Arc::new(PendingWrites::default()),
        );
        let device = switch_device(0);
        let device_id = device.id.clone();

        let result =
            controller.execute(DispatchId::new(), control_device(device, "switch0", Value::Boolean(true))).await;

        mock.assert_async().await;
        assert_eq!(
            result,
            Err(vec![CommandFailure {
                device_id,
                reason: FailureReason::Unreachable,
                detail: "device was not found on the network".to_string(),
            }])
        );
    }

    #[tokio::test]
    async fn execute_sends_no_request_for_a_device_that_is_not_a_switch() {
        let mut server = mockito::Server::new_async().await;
        let mock = switch_set_mock(&mut server, Matcher::Any, 0).await;
        let controller = controller(&server, 0);
        let mut device = Arc::unwrap_or_clone(switch_device(0));
        device.r#type = DeviceType::Light;

        let result = controller
            .execute(DispatchId::new(), control_device(Arc::new(device), "switch0", Value::Boolean(true)))
            .await;
        assert_eq!(result, Ok(()));

        mock.assert_async().await;
    }

    #[tokio::test]
    async fn execute_sends_no_request_when_the_command_has_no_value_for_the_switch() {
        let mut server = mockito::Server::new_async().await;
        let mock = switch_set_mock(&mut server, Matcher::Any, 0).await;
        let controller = controller(&server, 0);

        let result = controller
            .execute(DispatchId::new(), control_device(switch_device(0), "unknown", Value::Boolean(true)))
            .await;
        assert_eq!(result, Ok(()));

        mock.assert_async().await;
    }

    #[tokio::test]
    async fn execute_sends_no_request_when_the_value_is_not_a_boolean() {
        let mut server = mockito::Server::new_async().await;
        let mock = switch_set_mock(&mut server, Matcher::Any, 0).await;
        let controller = controller(&server, 0);

        let result = controller
            .execute(DispatchId::new(), control_device(switch_device(0), "switch0", Value::String("on".to_string())))
            .await;
        assert_eq!(result, Ok(()));

        mock.assert_async().await;
    }

    #[tokio::test]
    async fn execute_sends_no_request_when_the_switch_has_no_component_id() {
        let mut server = mockito::Server::new_async().await;
        let mock = switch_set_mock(&mut server, Matcher::Any, 0).await;
        let controller = controller(&server, 0);
        let mut device = Arc::unwrap_or_clone(switch_device(0));
        device.properties.remove("switch0");
        device.properties.insert(
            "switch0".to_string(),
            Box::new(BooleanProperty::new("switch0".to_string(), PropertyType::On, false, None, false)),
        );

        let result = controller
            .execute(DispatchId::new(), control_device(Arc::new(device), "switch0", Value::Boolean(true)))
            .await;
        assert_eq!(result, Ok(()));

        mock.assert_async().await;
    }

    #[tokio::test]
    async fn execute_controls_every_switch_in_the_command() {
        let mut server = mockito::Server::new_async().await;
        let switch0 = switch_set_mock(&mut server, Matcher::Json(json!({"id": 0, "on": true})), 1).await;
        let switch1 = switch_set_mock(&mut server, Matcher::Json(json!({"id": 1, "on": false})), 1).await;
        let controller = controller_with_switches(&server, &[0, 1]);
        let command = control_switches(
            switches_device(&[0, 1]),
            &[("switch0", Value::Boolean(true)), ("switch1", Value::Boolean(false))],
        );

        let result = controller.execute(DispatchId::new(), command).await;
        assert_eq!(result, Ok(()));

        switch0.assert_async().await;
        switch1.assert_async().await;
    }

    #[tokio::test]
    async fn execute_only_controls_the_switches_in_the_command() {
        let mut server = mockito::Server::new_async().await;
        let switch0 = switch_set_mock(&mut server, Matcher::Json(json!({"id": 0, "on": true})), 0).await;
        let switch1 = switch_set_mock(&mut server, Matcher::Json(json!({"id": 1, "on": true})), 1).await;
        let controller = controller_with_switches(&server, &[0, 1]);
        let command = control_switches(switches_device(&[0, 1]), &[("switch1", Value::Boolean(true))]);

        let result = controller.execute(DispatchId::new(), command).await;
        assert_eq!(result, Ok(()));

        switch0.assert_async().await;
        switch1.assert_async().await;
    }

    #[tokio::test]
    async fn execute_controls_a_switch_that_is_not_the_first_component() {
        let mut server = mockito::Server::new_async().await;
        let mock = switch_set_mock(&mut server, Matcher::Json(json!({"id": 3, "on": true})), 1).await;
        let controller = controller_with_switches(&server, &[1, 3]);
        let command = control_switches(switches_device(&[1, 3]), &[("switch3", Value::Boolean(true))]);

        let result = controller.execute(DispatchId::new(), command).await;
        assert_eq!(result, Ok(()));

        mock.assert_async().await;
    }

    #[tokio::test]
    async fn execute_records_a_pending_write_for_the_switch() {
        let mut server = mockito::Server::new_async().await;
        switch_set_mock(&mut server, Matcher::Any, 1).await;
        let (controller, pending_writes) = controller_with_pending_writes(&server, &[0]);

        let result = controller
            .execute(DispatchId::new(), control_device(switch_device(0), "switch0", Value::Boolean(true)))
            .await;
        assert_eq!(result, Ok(()));

        assert!(pending_writes.confirm(PLUS_1_ID, 0, true, Instant::now()).is_some());
    }

    #[tokio::test]
    async fn execute_records_the_commanded_value() {
        let mut server = mockito::Server::new_async().await;
        switch_set_mock(&mut server, Matcher::Any, 1).await;
        let (controller, pending_writes) = controller_with_pending_writes(&server, &[0]);

        let result = controller
            .execute(DispatchId::new(), control_device(switch_device(0), "switch0", Value::Boolean(false)))
            .await;
        assert_eq!(result, Ok(()));

        assert!(pending_writes.confirm(PLUS_1_ID, 0, true, Instant::now()).is_none());
        assert!(pending_writes.confirm(PLUS_1_ID, 0, false, Instant::now()).is_some());
    }

    #[tokio::test]
    async fn execute_records_a_pending_write_for_every_switch_in_the_command() {
        let mut server = mockito::Server::new_async().await;
        switch_set_mock(&mut server, Matcher::Any, 2).await;
        let (controller, pending_writes) = controller_with_pending_writes(&server, &[0, 1]);
        let command = control_switches(
            switches_device(&[0, 1]),
            &[("switch0", Value::Boolean(true)), ("switch1", Value::Boolean(false))],
        );

        let result = controller.execute(DispatchId::new(), command).await;
        assert_eq!(result, Ok(()));

        assert!(pending_writes.confirm(PLUS_1_ID, 0, true, Instant::now()).is_some());
        assert!(pending_writes.confirm(PLUS_1_ID, 1, false, Instant::now()).is_some());
    }

    #[tokio::test]
    async fn execute_only_records_the_switches_in_the_command() {
        let mut server = mockito::Server::new_async().await;
        switch_set_mock(&mut server, Matcher::Any, 1).await;
        let (controller, pending_writes) = controller_with_pending_writes(&server, &[0, 1]);
        let command = control_switches(switches_device(&[0, 1]), &[("switch1", Value::Boolean(true))]);

        let result = controller.execute(DispatchId::new(), command).await;
        assert_eq!(result, Ok(()));

        assert!(pending_writes.confirm(PLUS_1_ID, 0, true, Instant::now()).is_none());
        assert!(pending_writes.confirm(PLUS_1_ID, 1, true, Instant::now()).is_some());
    }

    #[tokio::test]
    async fn execute_records_no_pending_write_for_a_device_that_was_not_probed() {
        let pending_writes = Arc::new(PendingWrites::default());
        let controller = ShellyController::new(
            Client::new(),
            watch::channel(Arc::new(HashMap::new())).1,
            Arc::clone(&pending_writes),
        );

        let result = controller
            .execute(DispatchId::new(), control_device(switch_device(0), "switch0", Value::Boolean(true)))
            .await;
        assert!(result.is_err());

        assert!(pending_writes.confirm(PLUS_1_ID, 0, true, Instant::now()).is_none());
    }

    #[tokio::test]
    async fn execute_records_no_pending_write_when_the_value_is_not_a_boolean() {
        let server = mockito::Server::new_async().await;
        let (controller, pending_writes) = controller_with_pending_writes(&server, &[0]);

        let result = controller
            .execute(DispatchId::new(), control_device(switch_device(0), "switch0", Value::String("on".to_string())))
            .await;
        assert_eq!(result, Ok(()));

        assert!(pending_writes.confirm(PLUS_1_ID, 0, true, Instant::now()).is_none());
    }

    #[tokio::test]
    async fn execute_records_no_pending_write_for_a_property_that_is_not_a_switch() {
        let server = mockito::Server::new_async().await;
        let (controller, pending_writes) = controller_with_pending_writes(&server, &[0]);

        let result = controller
            .execute(DispatchId::new(), control_device(switch_device(0), "unknown", Value::Boolean(true)))
            .await;
        assert_eq!(result, Ok(()));

        assert!(pending_writes.confirm(PLUS_1_ID, 0, true, Instant::now()).is_none());
    }

    async fn switch_set_mock(server: &mut ServerGuard, body: Matcher, expected_requests: usize) -> Mock {
        server
            .mock("POST", "/rpc/Switch.Set")
            .match_body(body)
            .with_body(r#"{"was_on":false}"#)
            .expect(expected_requests)
            .create_async()
            .await
    }

    /// A controller that knows the device at the mock server
    fn controller(server: &ServerGuard, switch_id: u32) -> ShellyController {
        controller_with_switches(server, &[switch_id])
    }

    fn controller_with_switches(server: &ServerGuard, switch_ids: &[u32]) -> ShellyController {
        controller_with_pending_writes(server, switch_ids).0
    }

    /// Like `controller_with_switches`, and exposes the pending writes the controller records
    fn controller_with_pending_writes(
        server: &ServerGuard,
        switch_ids: &[u32],
    ) -> (ShellyController, Arc<PendingWrites>) {
        let components: Vec<String> = switch_ids.iter().map(|id| switch_component(*id, false)).collect();
        let mut probed = probed_device(PLUS_1_ID, &components);
        probed.address = device_address(server.socket_address());
        let probed_devices = Arc::new(HashMap::from([(PLUS_1_ID.to_string(), Arc::new(probed))]));
        let pending_writes = Arc::new(PendingWrites::default());
        let controller =
            ShellyController::new(Client::new(), watch::channel(probed_devices).1, Arc::clone(&pending_writes));
        (controller, pending_writes)
    }

    fn switch_device(switch_id: u32) -> Arc<Device> {
        switches_device(&[switch_id])
    }

    fn switches_device(switch_ids: &[u32]) -> Arc<Device> {
        let components: Vec<String> = switch_ids.iter().map(|id| switch_component(*id, false)).collect();
        Arc::new(map_shelly(&probed_device(PLUS_1_ID, &components), Utc::now()).unwrap())
    }

    fn control_device(device: Arc<Device>, property: &str, value: Value) -> Command {
        control_switches(device, &[(property, value)])
    }

    fn control_switches(device: Arc<Device>, properties: &[(&str, Value)]) -> Command {
        let property = properties
            .iter()
            .map(|(name, value)| (name.to_string(), ResolvedPropertyCommand { value: value.clone(), transition: None }))
            .collect();
        Command::ControlDevice { device, property: Arc::new(property) }
    }
}
