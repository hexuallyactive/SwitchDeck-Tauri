export type PairedPlug = {
  id: number;
  peripheralId: string;
  displayName: string;
  macAddress: string;
  lastRelayOn: boolean | null;
  lastLoadWatts: number | null;
  lastOverload: boolean | null;
  mqttRoom: string;
  mqttDevice: string;
};

export type MqttBrokerSettings = {
  host: string;
  port: number;
  useTls: boolean;
  allowInsecureTls: boolean;
  username: string;
  password: string;
  autoConnectOnLaunch: boolean;
  topicPrefix: string;
  clientId: string;
};

export type DiscoveredPlug = {
  id: string;
  name: string;
  macAddress: string;
  rssi: number;
  loadWatts: number | null;
  overload: boolean | null;
  hasDelay: boolean | null;
  hasTimer: boolean | null;
};

export type ConnectionPhase =
  | "disconnected"
  | "connecting"
  | "discovering"
  | "ready"
  | "failed";

export type PlugRuntime = {
  id: string;
  name: string;
  macAddress: string;
  phase: ConnectionPhase;
  lastError: string | null;
  reportedPowerOn: boolean | null;
  reportedLoadWatts: number | null;
  plugOverload: boolean | null;
};

export type MqttUiState = {
  sessionState: "disconnected" | "connecting" | "connected" | "failed";
  lastError: string | null;
  lastReceived: string | null;
  brokerConnectedAt: string | null;
};

export type StatusSnapshot = {
  name: string;
  mac: string;
  mqttRoom: string;
  mqttDevice: string;
  connected: boolean;
  state: string;
  load: number | null;
};

export function sanitizeSegment(raw: string): string {
  return raw
    .trim()
    .toLowerCase()
    .replace(/ /g, "-")
    .replace(/[^a-z0-9-]/g, "");
}

export function mqttRoot(prefix: string): string {
  const p = prefix.trim().replace(/[^A-Za-z0-9-]/g, "");
  return p ? `${p}/switchdeck` : "switchdeck";
}

export function commandTopic(
  settings: MqttBrokerSettings,
  room: string,
  device: string,
): string {
  const root = mqttRoot(settings.topicPrefix);
  const r = sanitizeSegment(room) || "default";
  const d = sanitizeSegment(device) || "plug";
  return `${root}/${r}/${d}`;
}

export function statusTopic(
  settings: MqttBrokerSettings,
  room: string,
  device: string,
): string {
  return `${commandTopic(settings, room, device)}/status`;
}

export function roomSegment(plug: PairedPlug): string {
  return sanitizeSegment(plug.mqttRoom) || "default";
}

export function deviceSegment(plug: PairedPlug): string {
  const d = sanitizeSegment(plug.mqttDevice);
  if (d) return d;
  const n = sanitizeSegment(plug.displayName);
  if (n) return n;
  return plug.macAddress.replace(/:/g, "").toLowerCase() || "plug";
}

export function blocksPairing(d: DiscoveredPlug): boolean {
  return d.hasDelay === true || d.hasTimer === true;
}
