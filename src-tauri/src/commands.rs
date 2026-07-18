//! Tauri invoke commands.

use crate::ble::advertisement::sanitize_topic_segment;
use crate::ble::controller::{DiscoveredPlug, PlugRuntime, StatusSnapshot};
use crate::mqtt::MqttUiState;
use crate::store::{MqttBrokerSettings, PairedPlug};
use crate::AppState;
use std::collections::HashMap;
use std::sync::Arc;
use tauri::State;

#[tauri::command]
pub fn get_mqtt_settings(state: State<'_, AppState>) -> Result<MqttBrokerSettings, String> {
    state.store.get_mqtt_settings()
}

#[tauri::command]
pub fn save_mqtt_settings(
    state: State<'_, AppState>,
    settings: MqttBrokerSettings,
) -> Result<(), String> {
    state.store.save_mqtt_settings(&settings)
}

#[tauri::command]
pub fn list_plugs(state: State<'_, AppState>) -> Result<Vec<PairedPlug>, String> {
    state.store.list_plugs()
}

#[tauri::command]
pub fn update_plug(state: State<'_, AppState>, plug: PairedPlug) -> Result<(), String> {
    let mut p = plug;
    p.mqtt_room = sanitize_topic_segment(&p.mqtt_room);
    p.mqtt_device = sanitize_topic_segment(&p.mqtt_device);
    state.store.update_plug(&p)
}

#[tauri::command]
pub fn delete_plug(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    // Best-effort disconnect
    if let Ok(plugs) = state.store.list_plugs() {
        if let Some(plug) = plugs.into_iter().find(|p| p.id == id) {
            let ble = Arc::clone(&state.ble);
            let pid = plug.peripheral_id.clone();
            tauri::async_runtime::spawn(async move {
                let _ = ble.disconnect(&pid).await;
            });
        }
    }
    state.store.delete_plug(id)
}

#[tauri::command]
pub fn get_discovered(state: State<'_, AppState>) -> Vec<DiscoveredPlug> {
    state.ble.list_discovered()
}

#[tauri::command]
pub fn get_runtime(state: State<'_, AppState>) -> HashMap<String, PlugRuntime> {
    state.ble.list_runtime()
}

#[tauri::command]
pub fn is_scanning(state: State<'_, AppState>) -> bool {
    state.ble.is_scanning()
}

#[tauri::command]
pub async fn start_scan(state: State<'_, AppState>) -> Result<(), String> {
    state.ble.start_scan().await
}

#[tauri::command]
pub async fn stop_scan(state: State<'_, AppState>) -> Result<(), String> {
    state.ble.stop_scan().await
}

#[tauri::command]
pub fn pair_plug(
    state: State<'_, AppState>,
    peripheral_id: String,
    mqtt_room: Option<String>,
    mqtt_device: Option<String>,
) -> Result<PairedPlug, String> {
    state.ble.pair(&peripheral_id, mqtt_room, mqtt_device)
}

#[tauri::command]
pub async fn connect_plug(state: State<'_, AppState>, peripheral_id: String) -> Result<(), String> {
    state.ble.connect(&peripheral_id).await
}

#[tauri::command]
pub async fn disconnect_plug(
    state: State<'_, AppState>,
    peripheral_id: String,
) -> Result<(), String> {
    state.ble.disconnect(&peripheral_id).await
}

#[tauri::command]
pub async fn set_power(
    state: State<'_, AppState>,
    peripheral_id: String,
    on: bool,
) -> Result<(), String> {
    let _ = state.store.set_last_relay(&peripheral_id, on);
    state.ble.set_power(&peripheral_id, on).await
}

#[tauri::command]
pub async fn read_state(state: State<'_, AppState>, peripheral_id: String) -> Result<(), String> {
    state.ble.read_state(&peripheral_id).await
}

#[tauri::command]
pub fn mqtt_ui_state(state: State<'_, AppState>) -> MqttUiState {
    state.mqtt.ui_state()
}

#[tauri::command]
pub async fn mqtt_connect(state: State<'_, AppState>) -> Result<(), String> {
    state.mqtt.connect().await
}

#[tauri::command]
pub async fn mqtt_disconnect(state: State<'_, AppState>) -> Result<(), String> {
    state.mqtt.disconnect().await;
    Ok(())
}

#[tauri::command]
pub fn status_snapshots(state: State<'_, AppState>) -> Vec<StatusSnapshot> {
    state.ble.snapshots()
}

#[tauri::command]
pub fn mqtt_topic_helpers(
    state: State<'_, AppState>,
) -> Result<serde_json::Value, String> {
    let s = state.store.get_mqtt_settings()?;
    Ok(serde_json::json!({
        "root": s.switchdeck_root(),
        "subscribe": s.command_wildcard(),
        "broadcast": s.broadcast_topic(),
    }))
}
