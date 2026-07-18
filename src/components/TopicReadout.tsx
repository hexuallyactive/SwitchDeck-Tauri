import type { MqttBrokerSettings, PairedPlug } from "../lib/types";
import {
  commandTopic,
  deviceSegment,
  roomSegment,
  statusTopic,
} from "../lib/types";

export function TopicReadout({
  settings,
  plug,
}: {
  settings: MqttBrokerSettings;
  plug: PairedPlug;
}) {
  const room = roomSegment(plug);
  const device = deviceSegment(plug);
  return (
    <div>
      <div className="topic-line">
        <span className="label">Command</span>
        <span className="mono">{commandTopic(settings, room, device)}</span>
      </div>
      <div className="topic-line">
        <span className="label">Status</span>
        <span className="mono">{statusTopic(settings, room, device)}</span>
      </div>
    </div>
  );
}

export function Led({
  on,
  warn,
}: {
  on?: boolean;
  warn?: boolean;
}) {
  const cls = warn ? "led warn" : on ? "led on" : "led off";
  return <span className={cls} />;
}
