import { useCallback, useEffect, useState } from "react";
import "./App.css";
import {
  api,
  onBleDiscovered,
  onBleRuntime,
  onBleScanning,
  onMqttState,
} from "./lib/api";
import type {
  DiscoveredPlug,
  MqttBrokerSettings,
  MqttUiState,
  PairedPlug,
  PlugRuntime,
} from "./lib/types";
import { StatusPage } from "./pages/StatusPage";
import { SavedPage } from "./pages/SavedPage";
import { ScanPage } from "./pages/ScanPage";
import { MqttPage } from "./pages/MqttPage";

type Tab = "status" | "saved" | "scan" | "mqtt";

function App() {
  const [tab, setTab] = useState<Tab>("status");
  const [plugs, setPlugs] = useState<PairedPlug[]>([]);
  const [discovered, setDiscovered] = useState<DiscoveredPlug[]>([]);
  const [runtime, setRuntime] = useState<Record<string, PlugRuntime>>({});
  const [scanning, setScanning] = useState(false);
  const [settings, setSettings] = useState<MqttBrokerSettings | null>(null);
  const [mqtt, setMqtt] = useState<MqttUiState>({
    sessionState: "disconnected",
    lastError: null,
    lastReceived: null,
    brokerConnectedAt: null,
  });

  const refresh = useCallback(async () => {
    const [p, d, r, s, m, scan] = await Promise.all([
      api.listPlugs(),
      api.getDiscovered(),
      api.getRuntime(),
      api.getMqttSettings(),
      api.mqttUiState(),
      api.isScanning(),
    ]);
    setPlugs(p);
    setDiscovered(d);
    setRuntime(r);
    setSettings(s);
    setMqtt(m);
    setScanning(scan);
  }, []);

  useEffect(() => {
    refresh().catch(console.error);
    const unsubs: Array<() => void> = [];
    onBleDiscovered(setDiscovered).then((u) => unsubs.push(u));
    onBleRuntime(setRuntime).then((u) => unsubs.push(u));
    onBleScanning(setScanning).then((u) => unsubs.push(u));
    onMqttState(setMqtt).then((u) => unsubs.push(u));
    const t = setInterval(() => {
      api.listPlugs().then(setPlugs).catch(() => {});
    }, 5000);
    return () => {
      unsubs.forEach((u) => u());
      clearInterval(t);
    };
  }, [refresh]);

  return (
    <div className="app">
      <nav className="tab-bar">
        {(
          [
            ["status", "Status"],
            ["saved", "Saved"],
            ["scan", "Scan"],
            ["mqtt", "MQTT"],
          ] as const
        ).map(([id, label]) => (
          <button
            key={id}
            className={tab === id ? "active" : ""}
            onClick={() => setTab(id)}
          >
            {label}
          </button>
        ))}
      </nav>

      {tab === "status" ? (
        <StatusPage
          plugs={plugs}
          runtime={runtime}
          mqtt={mqtt}
          settings={settings}
        />
      ) : null}
      {tab === "saved" ? (
        <SavedPage
          plugs={plugs}
          runtime={runtime}
          settings={settings}
          onChange={refresh}
        />
      ) : null}
      {tab === "scan" ? (
        <ScanPage
          discovered={discovered}
          scanning={scanning}
          plugs={plugs}
          onChange={refresh}
        />
      ) : null}
      {tab === "mqtt" ? (
        <MqttPage
          settings={settings}
          setSettings={setSettings}
          mqtt={mqtt}
          plugs={plugs}
        />
      ) : null}
    </div>
  );
}

export default App;
