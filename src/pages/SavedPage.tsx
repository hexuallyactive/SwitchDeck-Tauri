import { useState } from "react";
import { api } from "../lib/api";
import { TopicReadout, Led } from "../components/TopicReadout";
import type {
  MqttBrokerSettings,
  PairedPlug,
  PlugRuntime,
} from "../lib/types";

export function SavedPage({
  plugs,
  runtime,
  settings,
  onChange,
}: {
  plugs: PairedPlug[];
  runtime: Record<string, PlugRuntime>;
  settings: MqttBrokerSettings | null;
  onChange: () => void;
}) {
  return (
    <div>
      <h1>Paired plugs</h1>
      {plugs.length === 0 ? (
        <div className="card muted">No paired plugs. Use Scan to pair a device.</div>
      ) : (
        plugs.map((plug) => (
          <SavedCard
            key={plug.id}
            plug={plug}
            rt={runtime[plug.peripheralId]}
            settings={settings}
            onChange={onChange}
          />
        ))
      )}
    </div>
  );
}

function SavedCard({
  plug,
  rt,
  settings,
  onChange,
}: {
  plug: PairedPlug;
  rt?: PlugRuntime;
  settings: MqttBrokerSettings | null;
  onChange: () => void;
}) {
  const [room, setRoom] = useState(plug.mqttRoom);
  const [device, setDevice] = useState(plug.mqttDevice);
  const [name, setName] = useState(plug.displayName);
  const [renaming, setRenaming] = useState(false);
  const ready = rt?.phase === "ready";
  const on = rt?.reportedPowerOn ?? plug.lastRelayOn;
  const watts = rt?.reportedLoadWatts ?? plug.lastLoadWatts;

  async function saveMeta() {
    await api.updatePlug({
      ...plug,
      displayName: name.trim() || plug.displayName,
      mqttRoom: room,
      mqttDevice: device,
    });
    setRenaming(false);
    onChange();
  }

  return (
    <div className="card">
      <div className="row">
        <Led on={ready} />
        <div style={{ flex: 1 }}>
          {renaming ? (
            <div className="field">
              <label>Display name</label>
              <input value={name} onChange={(e) => setName(e.target.value)} />
            </div>
          ) : (
            <strong>{plug.displayName}</strong>
          )}
          <div className="mono muted">{plug.macAddress}</div>
          <div className="muted">State: {rt?.phase ?? "disconnected"}</div>
          <div>
            Relay:{" "}
            {on === null || on === undefined ? "unknown" : on ? "on" : "off"}
          </div>
          <div>
            Load:{" "}
            {watts == null ? "unknown" : `${watts.toFixed(1)} W`}
          </div>
          {rt?.lastError ? <div className="error">{rt.lastError}</div> : null}

          <div className="grid-2" style={{ marginTop: 10 }}>
            <div className="field">
              <label>Room</label>
              <input
                value={room}
                placeholder="default"
                onChange={(e) => setRoom(e.target.value)}
                onBlur={saveMeta}
              />
            </div>
            <div className="field">
              <label>Device</label>
              <input
                value={device}
                placeholder="device"
                onChange={(e) => setDevice(e.target.value)}
                onBlur={saveMeta}
              />
            </div>
          </div>

          {settings ? (
            <>
              <div className="muted" style={{ marginTop: 6 }}>
                MQTT topics
              </div>
              <TopicReadout
                settings={settings}
                plug={{ ...plug, mqttRoom: room, mqttDevice: device }}
              />
            </>
          ) : null}

          <div className="actions">
            {renaming ? (
              <>
                <button onClick={() => setRenaming(false)}>Cancel</button>
                <button className="primary" onClick={saveMeta}>
                  Save
                </button>
              </>
            ) : (
              <button onClick={() => setRenaming(true)}>Rename…</button>
            )}
            <button onClick={() => api.connectPlug(plug.peripheralId)}>
              Connect
            </button>
            <button onClick={() => api.disconnectPlug(plug.peripheralId)}>
              Disconnect
            </button>
            <button
              disabled={!ready}
              onClick={() => api.readState(plug.peripheralId)}
            >
              Read state
            </button>
            <button
              className="primary"
              disabled={!ready}
              onClick={async () => {
                await api.setPower(plug.peripheralId, true);
                onChange();
              }}
            >
              On
            </button>
            <button
              disabled={!ready}
              onClick={async () => {
                await api.setPower(plug.peripheralId, false);
                onChange();
              }}
            >
              Off
            </button>
            <button
              className="danger"
              onClick={async () => {
                await api.deletePlug(plug.id);
                onChange();
              }}
            >
              Remove
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
