import { api } from "../lib/api";
import { blocksPairing, type DiscoveredPlug, type PairedPlug } from "../lib/types";

export function ScanPage({
  discovered,
  scanning,
  plugs,
  onChange,
}: {
  discovered: DiscoveredPlug[];
  scanning: boolean;
  plugs: PairedPlug[];
  onChange: () => void;
}) {
  const pairedMacs = new Set(plugs.map((p) => p.macAddress.toUpperCase()));
  const pairedIds = new Set(plugs.map((p) => p.peripheralId));

  const pairable = discovered.filter(
    (d) =>
      !pairedMacs.has(d.macAddress.toUpperCase()) &&
      !pairedIds.has(d.id) &&
      !blocksPairing(d),
  );
  const blocked = discovered.filter(
    (d) =>
      !pairedMacs.has(d.macAddress.toUpperCase()) &&
      !pairedIds.has(d.id) &&
      blocksPairing(d),
  );

  return (
    <div>
      <h1>Scan</h1>
      <div className="card">
        <div className="actions" style={{ marginTop: 0 }}>
          <button
            className="primary"
            disabled={scanning}
            onClick={() => api.startScan()}
          >
            Start scan
          </button>
          <button disabled={!scanning} onClick={() => api.stopScan()}>
            Stop scan
          </button>
        </div>
        <div className="muted" style={{ marginTop: 8 }}>
          {scanning ? "Scanning for Plug Mini…" : "Idle"}
        </div>
      </div>

      <h2>Nearby Plug Mini</h2>
      {pairable.length === 0 && blocked.length === 0 ? (
        <div className="card muted">
          {discovered.length === 0
            ? scanning
              ? "Searching…"
              : "No devices yet. Start a scan."
            : "All nearby devices are already paired."}
        </div>
      ) : null}

      {pairable.map((d) => (
        <ScanCard key={d.id} row={d} pairingAllowed onChange={onChange} />
      ))}

      {blocked.length > 0 ? (
        <>
          <h2>Skipped ({blocked.length}) — timer or delay active</h2>
          {blocked.map((d) => (
            <ScanCard key={d.id} row={d} pairingAllowed={false} onChange={onChange} />
          ))}
        </>
      ) : null}
    </div>
  );
}

function ScanCard({
  row,
  pairingAllowed,
  onChange,
}: {
  row: DiscoveredPlug;
  pairingAllowed: boolean;
  onChange: () => void;
}) {
  const reason =
    row.hasDelay && row.hasTimer
      ? "Timer and delay active — clear in SwitchBot app before pairing"
      : row.hasDelay
        ? "Delay active — clear in SwitchBot app before pairing"
        : row.hasTimer
          ? "Timer active — clear in SwitchBot app before pairing"
          : null;

  return (
    <div className="card">
      <strong>{row.name}</strong>
      <div className="mono muted">{row.macAddress}</div>
      {reason ? <div className="warn">{reason}</div> : null}
      {row.loadWatts != null ? (
        <div>
          Load: {row.loadWatts.toFixed(1)} W
          {row.overload ? <span className="error"> Overload</span> : null}
        </div>
      ) : null}
      <div className="muted">RSSI {row.rssi} dBm</div>
      <div className="actions">
        <button
          className="primary"
          disabled={!pairingAllowed}
          onClick={async () => {
            await api.pairPlug(row.id);
            onChange();
          }}
        >
          Pair
        </button>
        <button onClick={() => api.connectPlug(row.id)}>Connect</button>
      </div>
    </div>
  );
}
