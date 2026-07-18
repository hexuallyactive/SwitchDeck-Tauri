//! MQTT client for SwitchDeck command/status topics.

use crate::ble::PlugController;
use crate::store::{MqttBrokerSettings, Store};
use parking_lot::Mutex;
use rumqttc::{AsyncClient, Event, Incoming, MqttOptions, QoS};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio::sync::RwLock;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum MqttSessionState {
    Disconnected,
    Connecting,
    Connected,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MqttUiState {
    pub session_state: MqttSessionState,
    pub last_error: Option<String>,
    pub last_received: Option<String>,
    pub broker_connected_at: Option<String>,
}

#[derive(Deserialize)]
struct RelayCommand {
    state: String,
}

pub struct MqttController {
    store: Store,
    ble: Arc<PlugController>,
    app: AppHandle,
    ui: Mutex<MqttUiState>,
    client: RwLock<Option<AsyncClient>>,
    desired: Mutex<bool>,
    publish_task: Mutex<Option<tokio::task::JoinHandle<()>>>,
}

impl MqttController {
    pub fn new(store: Store, ble: Arc<PlugController>, app: AppHandle) -> Arc<Self> {
        Arc::new(Self {
            store,
            ble,
            app,
            ui: Mutex::new(MqttUiState {
                session_state: MqttSessionState::Disconnected,
                last_error: None,
                last_received: None,
                broker_connected_at: None,
            }),
            client: RwLock::new(None),
            desired: Mutex::new(false),
            publish_task: Mutex::new(None),
        })
    }

    pub fn ui_state(&self) -> MqttUiState {
        self.ui.lock().clone()
    }

    fn emit_ui(&self) {
        let _ = self.app.emit("mqtt-state", self.ui_state());
    }

    pub async fn connect(self: &Arc<Self>) -> Result<(), String> {
        let mut settings = self.store.get_mqtt_settings()?;
        let host = settings.host.trim().to_string();
        if host.is_empty() {
            return Err("Host is required".into());
        }
        if settings.client_id.trim().is_empty() {
            settings.client_id = format!("SwitchDeck-{}", Uuid::new_v4());
            self.store.save_mqtt_settings(&settings)?;
        }

        *self.desired.lock() = true;
        {
            let mut ui = self.ui.lock();
            ui.session_state = MqttSessionState::Connecting;
            ui.last_error = None;
        }
        self.emit_ui();

        // Drop previous client
        *self.client.write().await = None;
        self.stop_publish_loop();

        let mut opts = MqttOptions::new(settings.client_id.clone(), &host, settings.port);
        opts.set_keep_alive(Duration::from_secs(60));
        opts.set_clean_session(true);
        if !settings.username.is_empty() {
            opts.set_credentials(&settings.username, &settings.password);
        }
        if settings.use_tls {
            // Prefer native TLS roots when available (rumqttc feature-dependent).
            // Brokers requiring custom/insecure TLS may need a later enhancement.
            let _ = settings.allow_insecure_tls;
            log::warn!("TLS requested — ensure rumqttc native-tls is available; insecure CA bypass is not implemented in v1");
        }

        let (client, mut eventloop) = AsyncClient::new(opts, 64);
        *self.client.write().await = Some(client.clone());

        let this = Arc::clone(self);
        let settings_clone = settings.clone();
        tokio::spawn(async move {
            loop {
                match eventloop.poll().await {
                    Ok(Event::Incoming(Incoming::ConnAck(_))) => {
                        {
                            let mut ui = this.ui.lock();
                            ui.session_state = MqttSessionState::Connected;
                            ui.broker_connected_at =
                                Some(chrono::Utc::now().to_rfc3339());
                            ui.last_error = None;
                        }
                        this.emit_ui();
                        let root = settings_clone.switchdeck_root();
                        let commands = format!("{root}/+/+");
                        let broadcast = settings_clone.broadcast_topic();
                        if let Err(e) = client.subscribe(&commands, QoS::ExactlyOnce).await {
                            log::warn!("MQTT subscribe {commands} failed: {e}");
                        }
                        if let Err(e) = client.subscribe(&broadcast, QoS::ExactlyOnce).await {
                            log::warn!("MQTT subscribe {broadcast} failed: {e}");
                        } else {
                            log::info!("MQTT subscribed to broadcast {broadcast}");
                        }
                        this.start_publish_loop();
                    }
                    Ok(Event::Incoming(Incoming::Publish(p))) => {
                        let topic = p.topic.clone();
                        let payload = String::from_utf8_lossy(&p.payload).to_string();
                        {
                            let mut ui = this.ui.lock();
                            let preview = if payload.len() > 200 {
                                format!("{}…", &payload[..200])
                            } else {
                                payload.clone()
                            };
                            ui.last_received = Some(format!("{topic}: {preview}"));
                        }
                        this.emit_ui();
                        // Don't block the MQTT event loop on BLE I/O.
                        let cmd = Arc::clone(&this);
                        tokio::spawn(async move {
                            cmd.handle_command(&topic, &payload).await;
                        });
                    }
                    Ok(Event::Incoming(Incoming::Disconnect)) => {
                        this.on_disconnect(Some("Broker disconnected".into())).await;
                        break;
                    }
                    Err(e) => {
                        this.on_disconnect(Some(e.to_string())).await;
                        break;
                    }
                    _ => {}
                }
            }
        });

        Ok(())
    }

    async fn on_disconnect(&self, err: Option<String>) {
        self.stop_publish_loop();
        *self.client.write().await = None;
        {
            let mut ui = self.ui.lock();
            ui.session_state = if err.is_some() {
                MqttSessionState::Failed
            } else {
                MqttSessionState::Disconnected
            };
            ui.broker_connected_at = None;
            ui.last_error = err;
        }
        self.emit_ui();
        // Auto-reconnect is handled by the 90s maintenance loop when `desired` is true.
    }

    pub async fn disconnect(&self) {
        *self.desired.lock() = false;
        self.stop_publish_loop();
        if let Some(client) = self.client.write().await.take() {
            let _ = client.disconnect().await;
        }
        {
            let mut ui = self.ui.lock();
            ui.session_state = MqttSessionState::Disconnected;
            ui.broker_connected_at = None;
            ui.last_error = None;
        }
        self.emit_ui();
    }

    async fn handle_command(self: &Arc<Self>, topic: &str, payload: &str) {
        let settings = match self.store.get_mqtt_settings() {
            Ok(s) => s,
            Err(_) => return,
        };
        let root = settings.switchdeck_root();
        let prefix = format!("{root}/");
        if !topic.starts_with(&prefix) {
            return;
        }
        let remainder = &topic[prefix.len()..];
        let on = match parse_relay(payload) {
            Some(v) => v,
            None => return,
        };

        if remainder == "broadcast" {
            let _ = self.ble.set_power_all(on).await;
            return;
        }

        let parts: Vec<&str> = remainder.split('/').collect();
        if parts.len() != 2 {
            return;
        }
        let room = crate::ble::advertisement::sanitize_topic_segment(parts[0]);
        let device = crate::ble::advertisement::sanitize_topic_segment(parts[1]);
        if room.is_empty() || device.is_empty() {
            return;
        }
        let _ = self.ble.set_power_by_room_device(&room, &device, on).await;
    }

    fn start_publish_loop(self: &Arc<Self>) {
        self.stop_publish_loop();
        let this = Arc::clone(self);
        let handle = tokio::spawn(async move {
            loop {
                this.publish_all_statuses().await;
                tokio::time::sleep(Duration::from_secs(30)).await;
                if this.ui.lock().session_state != MqttSessionState::Connected {
                    break;
                }
            }
        });
        *self.publish_task.lock() = Some(handle);
    }

    fn stop_publish_loop(&self) {
        if let Some(h) = self.publish_task.lock().take() {
            h.abort();
        }
    }

    async fn publish_all_statuses(&self) {
        let client = match self.client.read().await.as_ref() {
            Some(c) => c.clone(),
            None => return,
        };
        let settings = match self.store.get_mqtt_settings() {
            Ok(s) => s,
            Err(_) => return,
        };
        for snap in self.ble.snapshots() {
            let topic = settings.status_topic(&snap.mqtt_room, &snap.mqtt_device);
            let body = serde_json::json!({
                "name": snap.name,
                "mac": snap.mac,
                "connected": snap.connected,
                "state": snap.state,
                "load": snap.load,
            });
            let _ = client
                .publish(topic, QoS::AtMostOnce, false, body.to_string())
                .await;
        }
    }

    pub async fn maintain(self: &Arc<Self>) {
        if !*self.desired.lock() {
            // Auto-launch preference
            if let Ok(s) = self.store.get_mqtt_settings() {
                if s.auto_connect_on_launch && !s.host.trim().is_empty() {
                    let _ = self.connect().await;
                }
            }
            return;
        }
        let state = self.ui.lock().session_state.clone();
        if matches!(
            state,
            MqttSessionState::Disconnected | MqttSessionState::Failed
        ) {
            let _ = self.connect().await;
        }
    }

    pub fn connect_if_configured(self: &Arc<Self>) {
        if let Ok(s) = self.store.get_mqtt_settings() {
            // Auto-connect whenever a broker host is configured. The
            // `auto_connect_on_launch` flag still gates reconnect via maintain().
            if !s.host.trim().is_empty() {
                let this = Arc::clone(self);
                // setup() is sync and not on a Tokio worker — use Tauri's runtime.
                tauri::async_runtime::spawn(async move {
                    if let Err(e) = this.connect().await {
                        log::warn!("MQTT auto-connect failed: {e}");
                    }
                });
            }
        }
    }
}

fn parse_relay(payload: &str) -> Option<bool> {
    let cmd: RelayCommand = serde_json::from_str(payload.trim()).ok()?;
    match cmd.state.trim().to_uppercase().as_str() {
        "ON" => Some(true),
        "OFF" => Some(false),
        _ => None,
    }
}

#[allow(dead_code)]
pub fn topics_preview(settings: &MqttBrokerSettings) -> serde_json::Value {
    serde_json::json!({
        "subscribe": settings.command_wildcard(),
        "broadcast": settings.broadcast_topic(),
        "root": settings.switchdeck_root(),
    })
}
