import { useEffect, useState } from "react";
import { api } from "../lib/api";
import { TopicReadout } from "../components/TopicReadout";
import type { MqttBrokerSettings, MqttUiState, PairedPlug } from "../lib/types";
import { mqttRoot } from "../lib/types";

export function MqttPage({
  settings,
  setSettings,
  mqtt,
  plugs,
}: {
  settings: MqttBrokerSettings | null;
  setSettings: (s: MqttBrokerSettings) => void;
  mqtt: MqttUiState;
  plugs: PairedPlug[];
}) {
  const [local, setLocal] = useState<MqttBrokerSettings | null>(settings);
  const [helpers, setHelpers] = useState<{
    root: string;
    subscribe: string;
    broadcast: string;
  } | null>(null);

  useEffect(() => {
    setLocal(settings);
  }, [settings]);

  useEffect(() => {
    api.mqttTopicHelpers().then(setHelpers).catch(() => {});
  }, [settings?.topicPrefix]);

  if (!local) {
    return <div className="card muted">Loading broker settings…</div>;
  }

  async function save(next: MqttBrokerSettings) {
    setLocal(next);
    setSettings(next);
    await api.saveMqttSettings(next);
    const h = await api.mqttTopicHelpers();
    setHelpers(h);
  }

  return (
    <div>
      <h1>MQTT broker</h1>
      <div className="card">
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
        {mqtt.lastError ? <div className="error">{mqtt.lastError}</div> : null}
        {mqtt.lastReceived ? (
          <div className="mono muted" style={{ marginTop: 6 }}>
            {mqtt.lastReceived}
          </div>
        ) : null}
        <div className="actions">
          <button
            className="primary"
            disabled={
              mqtt.sessionState === "connecting" ||
              mqtt.sessionState === "connected"
            }
            onClick={() => api.mqttConnect()}
          >
            Connect
          </button>
          <button
            disabled={mqtt.sessionState === "disconnected"}
            onClick={() => api.mqttDisconnect()}
          >
            Disconnect
          </button>
        </div>
      </div>

      <div className="card">
        <div className="field">
          <label>Host</label>
          <input
            value={local.host}
            placeholder="broker.example.com"
            onChange={(e) => setLocal({ ...local, host: e.target.value })}
            onBlur={() => save(local)}
          />
        </div>
        <div className="field">
          <label>Port</label>
          <input
            type="number"
            value={local.port}
            onChange={(e) =>
              setLocal({ ...local, port: Number(e.target.value) || 1883 })
            }
            onBlur={() => save(local)}
          />
        </div>
        <label className="field" style={{ display: "flex", gap: 8, alignItems: "center" }}>
          <input
            type="checkbox"
            checked={local.useTls}
            onChange={(e) => save({ ...local, useTls: e.target.checked })}
          />
          TLS (SSL)
        </label>
        <label className="field" style={{ display: "flex", gap: 8, alignItems: "center" }}>
          <input
            type="checkbox"
            checked={local.allowInsecureTls}
            disabled={!local.useTls}
            onChange={(e) =>
              save({ ...local, allowInsecureTls: e.target.checked })
            }
          />
          Allow insecure TLS (noted; full CA bypass TBD)
        </label>
        <div className="field">
          <label>Username</label>
          <input
            value={local.username}
            onChange={(e) => setLocal({ ...local, username: e.target.value })}
            onBlur={() => save(local)}
          />
        </div>
        <div className="field">
          <label>Password</label>
          <input
            type="password"
            value={local.password}
            onChange={(e) => setLocal({ ...local, password: e.target.value })}
            onBlur={() => save(local)}
          />
        </div>
        <div className="field">
          <label>Topic prefix</label>
          <input
            value={local.topicPrefix}
            placeholder="Optional, e.g. home"
            onChange={(e) =>
              setLocal({
                ...local,
                topicPrefix: e.target.value.replace(/[^A-Za-z0-9-]/g, ""),
              })
            }
            onBlur={() => save(local)}
          />
        </div>
        <div className="muted">
          Optional prefix before switchdeck (e.g. home →{" "}
          {mqttRoot(local.topicPrefix || "home")}/…). Reconnect MQTT after changing.
        </div>

        <h2>Topics</h2>
        {helpers ? (
          <>
            <div className="topic-line">
              <span className="label">Subscribe</span>
              <span className="mono">{helpers.subscribe}</span>
            </div>
            <div className="topic-line">
              <span className="label">Broadcast</span>
              <span className="mono">{helpers.broadcast}</span>
            </div>
          </>
        ) : null}
        <div className="muted" style={{ marginTop: 8 }}>
          Send {"{\"state\":\"ON\"}"} or {"{\"state\":\"OFF\"}"} to a plug’s command
          topic, or to Broadcast to control every paired plug at once. Status JSON is
          published on …/status.
        </div>

        <h2>Paired plug topics</h2>
        {plugs.length === 0 ? (
          <div className="muted">Pair a plug to list topics.</div>
        ) : (
          plugs.map((plug) => (
            <div key={plug.id} style={{ marginBottom: 10 }}>
              <strong>{plug.displayName}</strong>
              <TopicReadout settings={local} plug={plug} />
            </div>
          ))
        )}

        <label className="field" style={{ display: "flex", gap: 8, alignItems: "center", marginTop: 12 }}>
          <input
            type="checkbox"
            checked={local.autoConnectOnLaunch}
            onChange={(e) =>
              save({ ...local, autoConnectOnLaunch: e.target.checked })
            }
          />
          Reconnect if the broker drops
        </label>
        <div className="field">
          <label>Client ID</label>
          <input
            value={local.clientId}
            placeholder="Auto-generated if empty"
            onChange={(e) => setLocal({ ...local, clientId: e.target.value })}
            onBlur={() => save(local)}
          />
        </div>
      </div>
    </div>
  );
}
