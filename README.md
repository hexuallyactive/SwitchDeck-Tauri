# SwitchDeck (Tauri)

Cross-platform desktop port of [SwitchDeck](../SwitchDeck): control SwitchBot Plug Mini devices over BLE and expose them on MQTT.

The original macOS Swift app is unchanged. This is a sibling project.

## Stack

- **Tauri 2** + React + TypeScript UI
- **Rust** backend: `btleplug` (BLE), `rumqttc` (MQTT), `rusqlite` (settings + paired plugs)
- System tray: closing the window hides to tray; Quit from the tray menu

## MQTT topics

Same contract as the Swift app:

| Purpose | Topic | Payload |
|---------|-------|---------|
| Subscribe | `{prefix/}switchdeck/+/+` | — |
| Command | `{prefix/}switchdeck/{room}/{device}` | `{"state":"ON"}` or `{"state":"OFF"}` |
| Broadcast | `{prefix/}switchdeck/broadcast` | same |
| Status (publish) | `{prefix/}switchdeck/{room}/{device}/status` | JSON status |

Room/device segments are set per plug on the Saved tab.

## Develop

Prerequisites: Node 20+, Rust stable, platform BLE stack (see below).

```bash
cd SwitchDeck-tauri
npm install
npm run tauri dev
```

Data is stored under the OS app data dir, e.g. macOS:

`~/Library/Application Support/SwitchDeck-tauri/switchdeck.db`

## Platform notes / permissions

### macOS

- Grant **Bluetooth** when prompted (or System Settings → Privacy & Security → Bluetooth).
- `Info.plist` includes `NSBluetoothAlwaysUsageDescription`.
- First scan may require the app to be in the foreground.

### Windows

- Bluetooth radio on; Windows Bluetooth stack (WinRT) via `btleplug`.
- Run as a normal user; no special capability XML required for desktop BLE in most setups.
- Advertisement manufacturer data availability can vary by adapter/driver — if plugs don’t appear, try another dongle or ensure the plug is advertising nearby.

### Linux

- BlueZ required (`bluetoothd` running).
- User typically needs access to the Bluetooth D-Bus/API (membership in `bluetooth` group, or appropriate polkit rules).
- Example:

```bash
sudo usermod -aG bluetooth $USER
# then log out/in
```

## Feature parity (v1)

- Scan / filter Plug Mini (service type `g`/`j`, manufacturer fallback)
- Skip pairing when timer/delay flags are set
- Pair, connect, on/off, read state
- MQTT connect, command, broadcast, 30s status publish
- Sticky `last_relay_on` reapplied after connect (same as Swift)
- 90s maintenance reconnect for BLE + MQTT

## Build release

```bash
npm run tauri build
```
