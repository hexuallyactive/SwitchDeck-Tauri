import { invoke } from "@tauri-apps/api/core";
import { listen, UnlistenFn } from "@tauri-apps/api/event";
import type {
  DiscoveredPlug,
  MqttBrokerSettings,
  MqttUiState,
  PairedPlug,
  PlugRuntime,
  StatusSnapshot,
} from "./types";

export const api = {
  getMqttSettings: () => invoke<MqttBrokerSettings>("get_mqtt_settings"),
  saveMqttSettings: (settings: MqttBrokerSettings) =>
    invoke<void>("save_mqtt_settings", { settings }),
  listPlugs: () => invoke<PairedPlug[]>("list_plugs"),
  updatePlug: (plug: PairedPlug) => invoke<void>("update_plug", { plug }),
  deletePlug: (id: number) => invoke<void>("delete_plug", { id }),
  getDiscovered: () => invoke<DiscoveredPlug[]>("get_discovered"),
  getRuntime: () => invoke<Record<string, PlugRuntime>>("get_runtime"),
  isScanning: () => invoke<boolean>("is_scanning"),
  startScan: () => invoke<void>("start_scan"),
  stopScan: () => invoke<void>("stop_scan"),
  pairPlug: (peripheralId: string) =>
    invoke<PairedPlug>("pair_plug", { peripheralId }),
  connectPlug: (peripheralId: string) =>
    invoke<void>("connect_plug", { peripheralId }),
  disconnectPlug: (peripheralId: string) =>
    invoke<void>("disconnect_plug", { peripheralId }),
  setPower: (peripheralId: string, on: boolean) =>
    invoke<void>("set_power", { peripheralId, on }),
  readState: (peripheralId: string) =>
    invoke<void>("read_state", { peripheralId }),
  mqttUiState: () => invoke<MqttUiState>("mqtt_ui_state"),
  mqttConnect: () => invoke<void>("mqtt_connect"),
  mqttDisconnect: () => invoke<void>("mqtt_disconnect"),
  statusSnapshots: () => invoke<StatusSnapshot[]>("status_snapshots"),
  mqttTopicHelpers: () =>
    invoke<{ root: string; subscribe: string; broadcast: string }>(
      "mqtt_topic_helpers",
    ),
};

export async function onBleDiscovered(
  cb: (rows: DiscoveredPlug[]) => void,
): Promise<UnlistenFn> {
  return listen<DiscoveredPlug[]>("ble-discovered", (e) => cb(e.payload));
}

export async function onBleRuntime(
  cb: (map: Record<string, PlugRuntime>) => void,
): Promise<UnlistenFn> {
  return listen<Record<string, PlugRuntime>>("ble-runtime", (e) =>
    cb(e.payload),
  );
}

export async function onBleScanning(
  cb: (scanning: boolean) => void,
): Promise<UnlistenFn> {
  return listen<boolean>("ble-scanning", (e) => cb(e.payload));
}

export async function onMqttState(
  cb: (state: MqttUiState) => void,
): Promise<UnlistenFn> {
  return listen<MqttUiState>("mqtt-state", (e) => cb(e.payload));
}
