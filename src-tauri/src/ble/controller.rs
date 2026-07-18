//! BLE Plug Mini controller using btleplug.

use crate::ble::advertisement::{
    automation_flags, is_plug_mini, load_power, normalize_mac_string, normalized_mac, on_state,
};
use crate::ble::constants::{
    COMMUNICATION_SERVICE, READ_STATE, REQ_CHARACTERISTIC, RESP_CHARACTERISTIC, TURN_OFF, TURN_ON,
};
use crate::store::{PairedPlug, Store};
use btleplug::api::{
    bleuuid::uuid_from_u16, Central, CentralEvent, CharPropFlags, Manager as _, Peripheral as _,
    ScanFilter, WriteType,
};
use btleplug::platform::{Adapter, Manager, Peripheral, PeripheralId};
use futures::{future::join_all, StreamExt};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tokio::sync::RwLock;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ConnectionPhase {
    Disconnected,
    Connecting,
    Discovering,
    Ready,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredPlug {
    pub id: String,
    pub name: String,
    pub mac_address: String,
    pub rssi: i16,
    pub load_watts: Option<f64>,
    pub overload: Option<bool>,
    pub has_delay: Option<bool>,
    pub has_timer: Option<bool>,
}

impl DiscoveredPlug {
    pub fn blocks_pairing(&self) -> bool {
        self.has_delay == Some(true) || self.has_timer == Some(true)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlugRuntime {
    pub id: String,
    pub name: String,
    pub mac_address: String,
    pub phase: ConnectionPhase,
    pub last_error: Option<String>,
    pub reported_power_on: Option<bool>,
    pub reported_load_watts: Option<f64>,
    pub plug_overload: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusSnapshot {
    pub name: String,
    pub mac: String,
    pub mqtt_room: String,
    pub mqtt_device: String,
    pub connected: bool,
    pub state: String,
    pub load: Option<f64>,
}

pub struct PlugController {
    store: Store,
    app: AppHandle,
    adapter: RwLock<Option<Adapter>>,
    peripherals: Mutex<HashMap<String, Peripheral>>,
    discovered: Mutex<HashMap<String, DiscoveredPlug>>,
    runtime: Mutex<HashMap<String, PlugRuntime>>,
    scanning: Mutex<bool>,
}

impl PlugController {
    pub fn new(store: Store, app: AppHandle) -> Arc<Self> {
        Arc::new(Self {
            store,
            app,
            adapter: RwLock::new(None),
            peripherals: Mutex::new(HashMap::new()),
            discovered: Mutex::new(HashMap::new()),
            runtime: Mutex::new(HashMap::new()),
            scanning: Mutex::new(false),
        })
    }

    async fn ensure_adapter(&self) -> Result<Adapter, String> {
        {
            let guard = self.adapter.read().await;
            if let Some(a) = guard.as_ref() {
                return Ok(a.clone());
            }
        }
        let manager = Manager::new().await.map_err(|e| e.to_string())?;
        let adapters = manager.adapters().await.map_err(|e| e.to_string())?;
        let adapter = adapters
            .into_iter()
            .next()
            .ok_or_else(|| "No Bluetooth adapter found".to_string())?;
        *self.adapter.write().await = Some(adapter.clone());
        Ok(adapter)
    }

    pub fn list_discovered(&self) -> Vec<DiscoveredPlug> {
        let mut v: Vec<_> = self.discovered.lock().values().cloned().collect();
        v.sort_by(|a, b| b.rssi.cmp(&a.rssi));
        v
    }

    pub fn list_runtime(&self) -> HashMap<String, PlugRuntime> {
        self.runtime.lock().clone()
    }

    pub fn is_scanning(&self) -> bool {
        *self.scanning.lock()
    }

    pub async fn start_scan(self: &Arc<Self>) -> Result<(), String> {
        if *self.scanning.lock() {
            return Ok(());
        }
        let adapter = self.ensure_adapter().await?;
        *self.scanning.lock() = true;
        let _ = self.app.emit("ble-scanning", true);

        let mut events = adapter.events().await.map_err(|e| e.to_string())?;
        adapter
            .start_scan(ScanFilter::default())
            .await
            .map_err(|e| e.to_string())?;

        let this = Arc::clone(self);
        tokio::spawn(async move {
            while let Some(event) = events.next().await {
                if !*this.scanning.lock() {
                    break;
                }
                if let CentralEvent::DeviceDiscovered(id)
                | CentralEvent::DeviceUpdated(id) = event
                {
                    if let Err(e) = this.handle_discovery(&adapter, id).await {
                        log::debug!("discovery: {e}");
                    }
                }
            }
        });
        Ok(())
    }

    pub async fn stop_scan(&self) -> Result<(), String> {
        *self.scanning.lock() = false;
        let _ = self.app.emit("ble-scanning", false);
        if let Some(adapter) = self.adapter.read().await.as_ref() {
            let _ = adapter.stop_scan().await;
        }
        Ok(())
    }

    async fn handle_discovery(&self, adapter: &Adapter, id: PeripheralId) -> Result<(), String> {
        let peripheral = adapter
            .peripheral(&id)
            .await
            .map_err(|e| e.to_string())?;
        let props = peripheral
            .properties()
            .await
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "no properties".to_string())?;

        // btleplug: manufacturer_data is HashMap<u16, Vec<u8>> without company ID prefix.
        // Rebuild full mfg blob as company_id LE + payload for our parser.
        let mfg_blob = props
            .manufacturer_data
            .iter()
            .find(|(cid, _)| **cid == 0x0969 || **cid == 0x0059)
            .map(|(cid, payload)| {
                let mut v = Vec::with_capacity(2 + payload.len());
                v.extend_from_slice(&cid.to_le_bytes());
                v.extend_from_slice(payload);
                v
            });

        let service_data = props
            .service_data
            .iter()
            .find(|(uuid, _)| {
                let s = uuid.to_string().to_uppercase();
                s.contains("FD3D") || s.contains("0D00") || **uuid == uuid_from_u16(0xFD3D)
            })
            .map(|(_, d)| d.as_slice());

        let mfg_ref = mfg_blob.as_deref();
        if let Some(mfg) = mfg_ref {
            if let Some(sd) = service_data {
                if crate::ble::advertisement::is_recognized_company_id(mfg)
                    && !crate::ble::advertisement::is_plug_mini_service_device_type(sd)
                {
                    let key = id_key(&id);
                    self.discovered.lock().remove(&key);
                    let _ = self.app.emit("ble-discovered", self.list_discovered());
                    return Ok(());
                }
            }
        }

        if !is_plug_mini(mfg_ref, service_data) {
            return Ok(());
        }
        let mfg = mfg_ref.ok_or_else(|| "no mfg".to_string())?;
        let mac = normalized_mac(mfg).unwrap_or_else(|| props.address.to_string());
        let flags = automation_flags(mfg);
        let load = load_power(mfg);
        let key = id_key(&id);
        let name = props
            .local_name
            .clone()
            .unwrap_or_else(|| "Plug Mini".into());

        let row = DiscoveredPlug {
            id: key.clone(),
            name,
            mac_address: normalize_mac_string(&mac),
            rssi: props.rssi.unwrap_or(-100),
            load_watts: load.map(|l| l.0),
            overload: load.map(|l| l.1),
            has_delay: flags.map(|f| f.0),
            has_timer: flags.map(|f| f.1),
        };

        if let Some(on) = on_state(mfg) {
            if let Ok(Some(_)) = self.store.find_by_peripheral(&key) {
                let _ = self.store.set_last_relay(&key, on);
            }
        }
        if let Some((watts, overload)) = load {
            let _ = self.store.set_last_load(&key, watts, overload);
            if let Some(rt) = self.runtime.lock().get_mut(&key) {
                rt.reported_load_watts = Some(watts);
                rt.plug_overload = Some(overload);
            }
        }

        self.peripherals.lock().insert(key.clone(), peripheral);
        self.discovered.lock().insert(key, row);
        let _ = self.app.emit("ble-discovered", self.list_discovered());
        let _ = self.app.emit("ble-runtime", self.list_runtime());
        Ok(())
    }

    pub fn pair(
        &self,
        peripheral_id: &str,
        mqtt_room: Option<String>,
        mqtt_device: Option<String>,
    ) -> Result<PairedPlug, String> {
        let disc = self
            .discovered
            .lock()
            .get(peripheral_id)
            .cloned()
            .ok_or_else(|| "Device not in scan results".to_string())?;
        if disc.blocks_pairing() {
            return Err("Plug has timer or delay active — clear in SwitchBot app first".into());
        }
        if self
            .store
            .list_plugs()?
            .iter()
            .any(|p| normalize_mac_string(&p.mac_address) == disc.mac_address)
        {
            return Err("Already paired".into());
        }
        let device_slug = disc.mac_address.replace(':', "").to_lowercase();
        let plug = PairedPlug {
            id: 0,
            peripheral_id: disc.id.clone(),
            display_name: device_slug.clone(),
            mac_address: disc.mac_address.clone(),
            last_relay_on: None,
            last_load_watts: disc.load_watts,
            last_overload: disc.overload,
            mqtt_room: mqtt_room.unwrap_or_else(|| "default".into()),
            mqtt_device: mqtt_device.unwrap_or(device_slug),
        };
        let id = self.store.insert_plug(&plug)?;
        let mut out = plug;
        out.id = id;
        Ok(out)
    }

    async fn resolve_peripheral(
        &self,
        peripheral_id: &str,
    ) -> Result<Peripheral, String> {
        if let Some(p) = self.peripherals.lock().get(peripheral_id).cloned() {
            return Ok(p);
        }

        let target_mac = self
            .store
            .find_by_peripheral(peripheral_id)?
            .map(|p| normalize_mac_string(&p.mac_address));

        // Prefer a recently scanned peripheral with the same MAC (OS IDs can change).
        if let Some(mac) = target_mac.as_ref() {
            let alt_id = self.discovered.lock().iter().find_map(|(id, disc)| {
                if normalize_mac_string(&disc.mac_address) == *mac {
                    Some(id.clone())
                } else {
                    None
                }
            });
            if let Some(alt_id) = alt_id {
                if let Some(p) = self.peripherals.lock().get(&alt_id).cloned() {
                    self.peripherals
                        .lock()
                        .insert(peripheral_id.to_string(), p.clone());
                    return Ok(p);
                }
            }
        }

        let adapter = self.ensure_adapter().await?;
        let peris = adapter.peripherals().await.map_err(|e| e.to_string())?;
        for p in peris {
            let key = id_key(&p.id());
            if key == peripheral_id {
                self.peripherals
                    .lock()
                    .insert(peripheral_id.to_string(), p.clone());
                return Ok(p);
            }
            if let Some(mac) = target_mac.as_ref() {
                if let Ok(Some(props)) = p.properties().await {
                    let mfg_blob = props
                        .manufacturer_data
                        .iter()
                        .find(|(cid, _)| **cid == 0x0969 || **cid == 0x0059)
                        .map(|(cid, payload)| {
                            let mut v = Vec::with_capacity(2 + payload.len());
                            v.extend_from_slice(&cid.to_le_bytes());
                            v.extend_from_slice(payload);
                            v
                        });
                    let resolved = mfg_blob
                        .as_deref()
                        .and_then(normalized_mac)
                        .map(|m| normalize_mac_string(&m))
                        .unwrap_or_else(|| normalize_mac_string(&props.address.to_string()));
                    if resolved == *mac {
                        self.peripherals
                            .lock()
                            .insert(peripheral_id.to_string(), p.clone());
                        self.peripherals.lock().insert(key, p.clone());
                        return Ok(p);
                    }
                }
            }
        }

        Err("Peripheral not found — start a scan near the plug first".into())
    }

    pub async fn connect(self: &Arc<Self>, peripheral_id: &str) -> Result<(), String> {
        let peripheral = self.resolve_peripheral(peripheral_id).await?;

        self.set_phase(peripheral_id, ConnectionPhase::Connecting, None);
        if !peripheral.is_connected().await.unwrap_or(false) {
            peripheral.connect().await.map_err(|e| {
                self.set_phase(peripheral_id, ConnectionPhase::Failed, Some(e.to_string()));
                e.to_string()
            })?;
        }
        // Skip rediscovery when CoreBluetooth already cached services.
        if peripheral.services().is_empty() {
            self.set_phase(peripheral_id, ConnectionPhase::Discovering, None);
            peripheral.discover_services().await.map_err(|e| {
                self.set_phase(peripheral_id, ConnectionPhase::Failed, Some(e.to_string()));
                e.to_string()
            })?;
        }

        // Enable notifications on RESP if present
        for service in peripheral.services() {
            if service.uuid != COMMUNICATION_SERVICE {
                continue;
            }
            for ch in service.characteristics {
                if ch.uuid == RESP_CHARACTERISTIC
                    && ch.properties.contains(CharPropFlags::NOTIFY)
                {
                    let _ = peripheral.subscribe(&ch).await;
                }
            }
        }

        self.set_phase(peripheral_id, ConnectionPhase::Ready, None);

        // Post-ready relay sync (parity with Swift)
        let this = Arc::clone(self);
        let pid = peripheral_id.to_string();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(40)).await;
            if let Ok(Some(plug)) = this.store.find_by_peripheral(&pid) {
                if let Some(on) = plug.last_relay_on {
                    let _ = this.set_power(&pid, on).await;
                } else {
                    let _ = this.read_state(&pid).await;
                }
            }
        });

        Ok(())
    }

    pub async fn disconnect(&self, peripheral_id: &str) -> Result<(), String> {
        let peripheral = self.peripherals.lock().get(peripheral_id).cloned();
        if let Some(p) = peripheral {
            let _ = p.disconnect().await;
        }
        self.set_phase(peripheral_id, ConnectionPhase::Disconnected, None);
        Ok(())
    }

    pub async fn set_power(&self, peripheral_id: &str, on: bool) -> Result<(), String> {
        let peripheral = self
            .peripherals
            .lock()
            .get(peripheral_id)
            .cloned()
            .ok_or_else(|| "Not connected".to_string())?;
        if !peripheral.is_connected().await.unwrap_or(false) {
            return Err("Not connected".into());
        }
        let cmd = if on { TURN_ON } else { TURN_OFF };
        let chars = peripheral.characteristics();
        let req = chars
            .iter()
            .find(|c| c.uuid == REQ_CHARACTERISTIC)
            .ok_or_else(|| "REQ characteristic missing".to_string())?
            .clone();
        // Prefer without-response — much lower latency for MQTT/UI toggles.
        let write_type = if req
            .properties
            .contains(CharPropFlags::WRITE_WITHOUT_RESPONSE)
        {
            WriteType::WithoutResponse
        } else {
            WriteType::WithResponse
        };
        peripheral
            .write(&req, cmd, write_type)
            .await
            .map_err(|e| e.to_string())?;
        let _ = self.store.set_last_relay(peripheral_id, on);
        if let Some(rt) = self.runtime.lock().get_mut(peripheral_id) {
            rt.reported_power_on = Some(on);
        }
        let _ = self.app.emit("ble-runtime", self.list_runtime());
        Ok(())
    }

    pub async fn read_state(&self, peripheral_id: &str) -> Result<(), String> {
        let peripheral = self
            .peripherals
            .lock()
            .get(peripheral_id)
            .cloned()
            .ok_or_else(|| "Not connected".to_string())?;
        let chars = peripheral.characteristics();
        let req = chars
            .iter()
            .find(|c| c.uuid == REQ_CHARACTERISTIC)
            .ok_or_else(|| "REQ characteristic missing".to_string())?
            .clone();
        peripheral
            .write(&req, READ_STATE, WriteType::WithResponse)
            .await
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn paired_macs(plugs: &[PairedPlug]) -> HashSet<String> {
        plugs
            .iter()
            .map(|p| normalize_mac_string(&p.mac_address))
            .collect()
    }

    fn discovered_macs(&self) -> HashSet<String> {
        self.discovered
            .lock()
            .values()
            .map(|d| normalize_mac_string(&d.mac_address))
            .collect()
    }

    /// Scan until every target MAC is seen, or `max` elapses — whichever first.
    async fn scan_for_macs(self: &Arc<Self>, targets: &HashSet<String>, max: Duration) {
        if targets.is_empty() {
            return;
        }
        let already = self.discovered_macs();
        if targets.iter().all(|m| already.contains(m)) {
            return;
        }

        let started_here = !self.is_scanning();
        if started_here {
            if let Err(e) = self.start_scan().await {
                log::warn!("BLE scan failed: {e}");
                return;
            }
        }

        let deadline = Instant::now() + max;
        while Instant::now() < deadline {
            let found = self.discovered_macs();
            if targets.iter().all(|m| found.contains(m)) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }

        if started_here {
            let _ = self.stop_scan().await;
        }
    }

    async fn connect_many(self: &Arc<Self>, ids: Vec<String>) {
        if ids.is_empty() {
            return;
        }
        let futs = ids.into_iter().map(|id| {
            let this = Arc::clone(self);
            async move {
                if let Err(e) = this.connect(&id).await {
                    log::debug!("connect {id}: {e}");
                }
            }
        });
        join_all(futs).await;
    }

    /// Scan briefly and connect paired plugs as soon as each is discovered.
    pub async fn connect_paired_on_launch(self: &Arc<Self>) {
        let plugs = match self.store.list_plugs() {
            Ok(p) if !p.is_empty() => p,
            _ => return,
        };
        log::info!("Auto-connecting {} paired plug(s)", plugs.len());

        let mac_to_id: HashMap<String, String> = plugs
            .iter()
            .map(|p| {
                (
                    normalize_mac_string(&p.mac_address),
                    p.peripheral_id.clone(),
                )
            })
            .collect();
        let mut pending: HashSet<String> = plugs.iter().map(|p| p.peripheral_id.clone()).collect();
        let mut in_flight = Vec::new();

        let started_here = !self.is_scanning();
        if started_here {
            if let Err(e) = self.start_scan().await {
                log::warn!("Startup BLE scan failed: {e}");
            }
        }

        // Connect each plug the moment its advertisement lands (max ~2s).
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline && !pending.is_empty() {
            let ready_now: Vec<String> = {
                let disc = self.discovered.lock();
                mac_to_id
                    .iter()
                    .filter_map(|(mac, pid)| {
                        if pending.contains(pid)
                            && disc
                                .values()
                                .any(|d| normalize_mac_string(&d.mac_address) == *mac)
                        {
                            Some(pid.clone())
                        } else {
                            None
                        }
                    })
                    .collect()
            };
            for pid in ready_now {
                pending.remove(&pid);
                let this = Arc::clone(self);
                in_flight.push(tokio::spawn(async move {
                    if let Err(e) = this.connect(&pid).await {
                        log::debug!("startup connect {pid}: {e}");
                    }
                }));
            }
            tokio::time::sleep(Duration::from_millis(40)).await;
        }

        if started_here {
            let _ = self.stop_scan().await;
        }

        // Anything not seen in ads — still try (adapter cache / prior peripherals).
        self.connect_many(pending.into_iter().collect()).await;
        for h in in_flight {
            let _ = h.await;
        }
    }

    pub async fn maintain(self: &Arc<Self>) {
        let plugs = match self.store.list_plugs() {
            Ok(p) => p,
            Err(_) => return,
        };
        let mut needs_ids = Vec::new();
        for plug in &plugs {
            let phase = self
                .runtime
                .lock()
                .get(&plug.peripheral_id)
                .map(|r| r.phase.clone());
            let needs = matches!(
                phase,
                None | Some(ConnectionPhase::Disconnected) | Some(ConnectionPhase::Failed)
            );
            if needs {
                needs_ids.push(plug.peripheral_id.clone());
            }
        }
        if needs_ids.is_empty() {
            return;
        }

        let missing = needs_ids
            .iter()
            .any(|id| !self.peripherals.lock().contains_key(id));
        if missing {
            let targets = Self::paired_macs(
                &plugs
                    .into_iter()
                    .filter(|p| needs_ids.contains(&p.peripheral_id))
                    .collect::<Vec<_>>(),
            );
            self.scan_for_macs(&targets, Duration::from_millis(1500))
                .await;
        }

        self.connect_many(needs_ids).await;
    }

    pub fn snapshots(&self) -> Vec<StatusSnapshot> {
        let plugs = self.store.list_plugs().unwrap_or_default();
        let runtime = self.runtime.lock();
        plugs
            .into_iter()
            .map(|plug| {
                let rt = runtime.get(&plug.peripheral_id);
                let connected = rt
                    .map(|r| r.phase == ConnectionPhase::Ready)
                    .unwrap_or(false);
                let relay = rt
                    .and_then(|r| r.reported_power_on)
                    .or(plug.last_relay_on);
                let state = match relay {
                    Some(true) => "ON",
                    Some(false) => "OFF",
                    None => "UNKNOWN",
                };
                let raw_load = rt
                    .and_then(|r| r.reported_load_watts)
                    .or(plug.last_load_watts);
                let load = if state == "OFF" {
                    Some(0.0)
                } else {
                    raw_load
                };
                StatusSnapshot {
                    name: plug.display_name.clone(),
                    mac: plug.mac_address.clone(),
                    mqtt_room: plug.mqtt_room_segment(),
                    mqtt_device: plug.mqtt_device_segment(),
                    connected,
                    state: state.into(),
                    load,
                }
            })
            .collect()
    }

    fn set_phase(&self, id: &str, phase: ConnectionPhase, err: Option<String>) {
        let mut map = self.runtime.lock();
        let entry = map.entry(id.to_string()).or_insert_with(|| {
            let plug = self.store.find_by_peripheral(id).ok().flatten();
            let disc = self.discovered.lock().get(id).cloned();
            PlugRuntime {
                id: id.to_string(),
                name: plug
                    .as_ref()
                    .map(|p| p.display_name.clone())
                    .or_else(|| disc.as_ref().map(|d| d.name.clone()))
                    .unwrap_or_else(|| "Plug".into()),
                mac_address: plug
                    .as_ref()
                    .map(|p| p.mac_address.clone())
                    .or_else(|| disc.as_ref().map(|d| d.mac_address.clone()))
                    .unwrap_or_default(),
                phase: ConnectionPhase::Disconnected,
                last_error: None,
                reported_power_on: plug.as_ref().and_then(|p| p.last_relay_on),
                reported_load_watts: plug.as_ref().and_then(|p| p.last_load_watts),
                plug_overload: plug.as_ref().and_then(|p| p.last_overload),
            }
        });
        entry.phase = phase;
        entry.last_error = err;
        drop(map);
        let _ = self.app.emit("ble-runtime", self.list_runtime());
    }

    pub async fn set_power_by_room_device(
        self: &Arc<Self>,
        room: &str,
        device: &str,
        on: bool,
    ) -> Result<(), String> {
        let plug = self
            .store
            .find_by_room_device(room, device)?
            .ok_or_else(|| "No plug for that room/device".to_string())?;
        let _ = self.store.set_last_relay(&plug.peripheral_id, on);
        if self
            .runtime
            .lock()
            .get(&plug.peripheral_id)
            .map(|r| r.phase == ConnectionPhase::Ready)
            .unwrap_or(false)
        {
            self.set_power(&plug.peripheral_id, on).await
        } else {
            let this = Arc::clone(self);
            let pid = plug.peripheral_id.clone();
            tokio::spawn(async move {
                if this.connect(&pid).await.is_ok() {
                    let _ = this.set_power(&pid, on).await;
                }
            });
            Ok(())
        }
    }

    pub async fn set_power_all(self: &Arc<Self>, on: bool) -> Result<(), String> {
        let plugs = self.store.list_plugs()?;
        for plug in &plugs {
            let _ = self.store.set_last_relay(&plug.peripheral_id, on);
        }

        let mut ready = Vec::new();
        let mut offline = Vec::new();
        for plug in plugs {
            let is_ready = self
                .runtime
                .lock()
                .get(&plug.peripheral_id)
                .map(|r| r.phase == ConnectionPhase::Ready)
                .unwrap_or(false);
            if is_ready {
                ready.push(plug.peripheral_id);
            } else {
                offline.push(plug.peripheral_id);
            }
        }

        let writes = ready.into_iter().map(|pid| {
            let this = Arc::clone(self);
            async move {
                let _ = this.set_power(&pid, on).await;
            }
        });
        join_all(writes).await;

        for pid in offline {
            let this = Arc::clone(self);
            tokio::spawn(async move {
                if this.connect(&pid).await.is_ok() {
                    let _ = this.set_power(&pid, on).await;
                }
            });
        }
        Ok(())
    }
}

fn id_key(id: &PeripheralId) -> String {
    format!("{id}")
}

// Silence unused Uuid import if not needed elsewhere in this module
#[allow(dead_code)]
fn _uuid_check() -> Uuid {
    COMMUNICATION_SERVICE
}
