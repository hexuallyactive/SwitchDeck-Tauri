//! SQLite persistence for paired plugs and MQTT broker settings.

use crate::ble::advertisement::{sanitize_topic_prefix, sanitize_topic_segment};
use parking_lot::Mutex;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairedPlug {
    pub id: i64,
    pub peripheral_id: String,
    pub display_name: String,
    pub mac_address: String,
    pub last_relay_on: Option<bool>,
    pub last_load_watts: Option<f64>,
    pub last_overload: Option<bool>,
    pub mqtt_room: String,
    pub mqtt_device: String,
}

impl PairedPlug {
    pub fn mqtt_room_segment(&self) -> String {
        let s = sanitize_topic_segment(&self.mqtt_room);
        if s.is_empty() {
            "default".into()
        } else {
            s
        }
    }

    pub fn mqtt_device_segment(&self) -> String {
        let from_device = sanitize_topic_segment(&self.mqtt_device);
        if !from_device.is_empty() {
            return from_device;
        }
        let from_name = sanitize_topic_segment(&self.display_name);
        if !from_name.is_empty() {
            return from_name;
        }
        let compact = self.mac_address.replace(':', "").to_lowercase();
        if compact.is_empty() {
            "plug".into()
        } else {
            compact
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MqttBrokerSettings {
    pub host: String,
    pub port: u16,
    pub use_tls: bool,
    pub allow_insecure_tls: bool,
    pub username: String,
    pub password: String,
    pub auto_connect_on_launch: bool,
    pub topic_prefix: String,
    pub client_id: String,
}

impl Default for MqttBrokerSettings {
    fn default() -> Self {
        Self {
            host: String::new(),
            port: 1883,
            use_tls: false,
            allow_insecure_tls: false,
            username: String::new(),
            password: String::new(),
            auto_connect_on_launch: true,
            topic_prefix: String::new(),
            client_id: String::new(),
        }
    }
}

impl MqttBrokerSettings {
    pub fn switchdeck_root(&self) -> String {
        let p = sanitize_topic_prefix(&self.topic_prefix);
        if p.is_empty() {
            "switchdeck".into()
        } else {
            format!("{p}/switchdeck")
        }
    }

    pub fn command_wildcard(&self) -> String {
        format!("{}/+/+", self.switchdeck_root())
    }

    pub fn broadcast_topic(&self) -> String {
        format!("{}/broadcast", self.switchdeck_root())
    }

    pub fn command_topic(&self, room: &str, device: &str) -> String {
        let r = sanitize_topic_segment(room);
        let d = sanitize_topic_segment(device);
        let r = if r.is_empty() { "default" } else { &r };
        let d = if d.is_empty() { "plug" } else { &d };
        format!("{}/{}/{}", self.switchdeck_root(), r, d)
    }

    pub fn status_topic(&self, room: &str, device: &str) -> String {
        format!("{}/status", self.command_topic(room, device))
    }
}

#[derive(Clone)]
pub struct Store {
    conn: Arc<Mutex<Connection>>,
}

impl Store {
    pub fn open(path: PathBuf) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let conn = Connection::open(path).map_err(|e| e.to_string())?;
        let store = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        store.migrate()?;
        Ok(store)
    }

    fn migrate(&self) -> Result<(), String> {
        let conn = self.conn.lock();
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS mqtt_settings (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                host TEXT NOT NULL DEFAULT '',
                port INTEGER NOT NULL DEFAULT 1883,
                use_tls INTEGER NOT NULL DEFAULT 0,
                allow_insecure_tls INTEGER NOT NULL DEFAULT 0,
                username TEXT NOT NULL DEFAULT '',
                password TEXT NOT NULL DEFAULT '',
                auto_connect_on_launch INTEGER NOT NULL DEFAULT 1,
                topic_prefix TEXT NOT NULL DEFAULT '',
                client_id TEXT NOT NULL DEFAULT ''
            );
            INSERT OR IGNORE INTO mqtt_settings (id) VALUES (1);

            CREATE TABLE IF NOT EXISTS paired_plugs (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                peripheral_id TEXT NOT NULL UNIQUE,
                display_name TEXT NOT NULL,
                mac_address TEXT NOT NULL,
                last_relay_on INTEGER,
                last_load_watts REAL,
                last_overload INTEGER,
                mqtt_room TEXT NOT NULL DEFAULT 'default',
                mqtt_device TEXT NOT NULL DEFAULT ''
            );
            "#,
        )
        .map_err(|e| e.to_string())
    }

    pub fn get_mqtt_settings(&self) -> Result<MqttBrokerSettings, String> {
        let conn = self.conn.lock();
        conn.query_row(
            "SELECT host, port, use_tls, allow_insecure_tls, username, password, auto_connect_on_launch, topic_prefix, client_id FROM mqtt_settings WHERE id = 1",
            [],
            |row| {
                Ok(MqttBrokerSettings {
                    host: row.get(0)?,
                    port: row.get::<_, i64>(1)? as u16,
                    use_tls: row.get::<_, i64>(2)? != 0,
                    allow_insecure_tls: row.get::<_, i64>(3)? != 0,
                    username: row.get(4)?,
                    password: row.get(5)?,
                    auto_connect_on_launch: row.get::<_, i64>(6)? != 0,
                    topic_prefix: row.get(7)?,
                    client_id: row.get(8)?,
                })
            },
        )
        .map_err(|e| e.to_string())
    }

    pub fn save_mqtt_settings(&self, s: &MqttBrokerSettings) -> Result<(), String> {
        let conn = self.conn.lock();
        conn.execute(
            "UPDATE mqtt_settings SET host=?1, port=?2, use_tls=?3, allow_insecure_tls=?4, username=?5, password=?6, auto_connect_on_launch=?7, topic_prefix=?8, client_id=?9 WHERE id=1",
            params![
                s.host,
                s.port as i64,
                s.use_tls as i64,
                s.allow_insecure_tls as i64,
                s.username,
                s.password,
                s.auto_connect_on_launch as i64,
                sanitize_topic_prefix(&s.topic_prefix),
                s.client_id,
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn list_plugs(&self) -> Result<Vec<PairedPlug>, String> {
        let conn = self.conn.lock();
        let mut stmt = conn
            .prepare(
                "SELECT id, peripheral_id, display_name, mac_address, last_relay_on, last_load_watts, last_overload, mqtt_room, mqtt_device FROM paired_plugs ORDER BY display_name COLLATE NOCASE",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok(PairedPlug {
                    id: row.get(0)?,
                    peripheral_id: row.get(1)?,
                    display_name: row.get(2)?,
                    mac_address: row.get(3)?,
                    last_relay_on: row
                        .get::<_, Option<i64>>(4)?
                        .map(|v| v != 0),
                    last_load_watts: row.get(5)?,
                    last_overload: row
                        .get::<_, Option<i64>>(6)?
                        .map(|v| v != 0),
                    mqtt_room: row.get(7)?,
                    mqtt_device: row.get(8)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())
    }

    pub fn insert_plug(&self, plug: &PairedPlug) -> Result<i64, String> {
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO paired_plugs (peripheral_id, display_name, mac_address, last_relay_on, last_load_watts, last_overload, mqtt_room, mqtt_device) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            params![
                plug.peripheral_id,
                plug.display_name,
                plug.mac_address,
                plug.last_relay_on.map(|b| b as i64),
                plug.last_load_watts,
                plug.last_overload.map(|b| b as i64),
                plug.mqtt_room,
                plug.mqtt_device,
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(conn.last_insert_rowid())
    }

    pub fn update_plug(&self, plug: &PairedPlug) -> Result<(), String> {
        let conn = self.conn.lock();
        conn.execute(
            "UPDATE paired_plugs SET display_name=?1, mac_address=?2, last_relay_on=?3, last_load_watts=?4, last_overload=?5, mqtt_room=?6, mqtt_device=?7 WHERE id=?8",
            params![
                plug.display_name,
                plug.mac_address,
                plug.last_relay_on.map(|b| b as i64),
                plug.last_load_watts,
                plug.last_overload.map(|b| b as i64),
                sanitize_topic_segment(&plug.mqtt_room),
                sanitize_topic_segment(&plug.mqtt_device),
                plug.id,
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_plug(&self, id: i64) -> Result<(), String> {
        let conn = self.conn.lock();
        conn.execute("DELETE FROM paired_plugs WHERE id=?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn set_last_relay(&self, peripheral_id: &str, on: bool) -> Result<(), String> {
        let conn = self.conn.lock();
        conn.execute(
            "UPDATE paired_plugs SET last_relay_on=?1 WHERE peripheral_id=?2",
            params![on as i64, peripheral_id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn set_last_load(
        &self,
        peripheral_id: &str,
        watts: f64,
        overload: bool,
    ) -> Result<(), String> {
        let conn = self.conn.lock();
        conn.execute(
            "UPDATE paired_plugs SET last_load_watts=?1, last_overload=?2 WHERE peripheral_id=?3",
            params![watts, overload as i64, peripheral_id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn find_by_peripheral(&self, peripheral_id: &str) -> Result<Option<PairedPlug>, String> {
        let conn = self.conn.lock();
        conn.query_row(
            "SELECT id, peripheral_id, display_name, mac_address, last_relay_on, last_load_watts, last_overload, mqtt_room, mqtt_device FROM paired_plugs WHERE peripheral_id=?1",
            params![peripheral_id],
            |row| {
                Ok(PairedPlug {
                    id: row.get(0)?,
                    peripheral_id: row.get(1)?,
                    display_name: row.get(2)?,
                    mac_address: row.get(3)?,
                    last_relay_on: row.get::<_, Option<i64>>(4)?.map(|v| v != 0),
                    last_load_watts: row.get(5)?,
                    last_overload: row.get::<_, Option<i64>>(6)?.map(|v| v != 0),
                    mqtt_room: row.get(7)?,
                    mqtt_device: row.get(8)?,
                })
            },
        )
        .optional()
        .map_err(|e| e.to_string())
    }

    pub fn find_by_room_device(
        &self,
        room: &str,
        device: &str,
    ) -> Result<Option<PairedPlug>, String> {
        let plugs = self.list_plugs()?;
        Ok(plugs
            .into_iter()
            .find(|p| p.mqtt_room_segment() == room && p.mqtt_device_segment() == device))
    }
}

pub fn default_db_path() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("SwitchDeck-tauri")
        .join("switchdeck.db")
}
