import { Led, TopicReadout } from "../components/TopicReadout";
import type {
  MqttBrokerSettings,
  MqttUiState,
  PairedPlug,
  PlugRuntime,
} from "../lib/types";
import { mqttRoot } from "../lib/types";

export function StatusPage({
  plugs,
  runtime,
  mqtt,
  settings,
}: {
  plugs: PairedPlug[];
  runtime: Record<string, PlugRuntime>;
  mqtt: MqttUiState;
  settings: MqttBrokerSettings | null;
}) {
  const mqttOn = mqtt.sessionState === "connected";
  return (
    <div>
      <h1>Status</h1>
      <h2>MQTT</h2>
      <div className="card">
        <div className="row">
          <Led
            on={mqttOn}
            warn={mqtt.sessionState === "connecting"}
          />
          <div>
            <div>
              <strong>
                {mqtt.sessionState === "connected"
                  ? "Connected"
                  : mqtt.sessionState === "connecting"
                    ? "Connecting…"
                    : mqtt.sessionState === "failed"
                      ? "Error"
                      : "Disconnected"}
              </strong>
            </div>
            {settings?.host ? (
              <div className="mono muted">
                {settings.host}:{settings.port}
              </div>
            ) : null}
            {settings ? (
              <div className="mono muted">{mqttRoot(settings.topicPrefix)}/…</div>
            ) : null}
            {mqtt.lastError && mqtt.sessionState !== "connected" ? (
              <div className="error">{mqtt.lastError}</div>
            ) : null}
          </div>
        </div>
      </div>

      <h2>Paired plugs</h2>
      {plugs.length === 0 ? (
        <div className="card muted">No paired plugs. Use Scan to pair a device.</div>
      ) : (
        plugs.map((plug) => {
          const rt = runtime[plug.peripheralId];
          const ready = rt?.phase === "ready";
          const on = rt?.reportedPowerOn ?? plug.lastRelayOn;
          return (
            <div className="card" key={plug.id}>
              <div className="row">
                <Led on={ready} />
                <div style={{ flex: 1 }}>
                  <strong>{plug.displayName}</strong>
                  <div className="mono muted">{plug.macAddress}</div>
                  {!ready ? (
                    <div className="muted">BLE: {rt?.phase ?? "disconnected"}</div>
                  ) : null}
                  <div>
                    Relay:{" "}
                    {on === null || on === undefined
                      ? "unknown"
                      : on
                        ? "on"
                        : "off"}
                    {rt?.reportedPowerOn == null && plug.lastRelayOn != null
                      ? " (saved)"
                      : ""}
                  </div>
                  {settings ? <TopicReadout settings={settings} plug={plug} /> : null}
                </div>
              </div>
            </div>
          );
        })
      )}
    </div>
  );
}
