mod ble;
mod commands;
mod mqtt;
mod store;

use ble::PlugController;
use mqtt::MqttController;
use store::{default_db_path, Store};
use std::sync::Arc;
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Manager, WindowEvent,
};

pub struct AppState {
    pub store: Store,
    pub ble: Arc<PlugController>,
    pub mqtt: Arc<MqttController>,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let _ = env_logger::try_init();

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let store = Store::open(default_db_path()).expect("open database");
            let ble = PlugController::new(store.clone(), app.handle().clone());
            let mqtt = MqttController::new(store.clone(), Arc::clone(&ble), app.handle().clone());

            // Auto-connect MQTT broker (when host is set) and all paired plugs.
            mqtt.connect_if_configured();
            let ble_boot = Arc::clone(&ble);
            tauri::async_runtime::spawn(async move {
                ble_boot.connect_paired_on_launch().await;
            });

            // Keep connections healthy; first pass after the boot connect settles.
            let ble_m = Arc::clone(&ble);
            let mqtt_m = Arc::clone(&mqtt);
            tauri::async_runtime::spawn(async move {
                loop {
                    tokio::time::sleep(std::time::Duration::from_secs(90)).await;
                    ble_m.maintain().await;
                    mqtt_m.maintain().await;
                }
            });

            app.manage(AppState {
                store,
                ble,
                mqtt,
            });

            // System tray
            let show_i = MenuItem::with_id(app, "show", "Show SwitchDeck", true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_i, &quit_i])?;

            let _tray = TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .menu(&menu)
                .tooltip("SwitchDeck")
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }
                    "quit" => {
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        if let Some(w) = app.get_webview_window("main") {
                            if w.is_visible().unwrap_or(false) {
                                let _ = w.hide();
                            } else {
                                let _ = w.show();
                                let _ = w.set_focus();
                            }
                        }
                    }
                })
                .build(app)?;

            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                // Hide to tray instead of quitting
                let _ = window.hide();
                api.prevent_close();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_mqtt_settings,
            commands::save_mqtt_settings,
            commands::list_plugs,
            commands::update_plug,
            commands::delete_plug,
            commands::get_discovered,
            commands::get_runtime,
            commands::is_scanning,
            commands::start_scan,
            commands::stop_scan,
            commands::pair_plug,
            commands::connect_plug,
            commands::disconnect_plug,
            commands::set_power,
            commands::read_state,
            commands::mqtt_ui_state,
            commands::mqtt_connect,
            commands::mqtt_disconnect,
            commands::status_snapshots,
            commands::mqtt_topic_helpers,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
