import {
  useEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
} from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import "./App.css";
import { buildJourney, type JourneyEntryKind } from "./journey";
import type { RuntimeEvent } from "./runtimeEvent";

const CONNECTION_STATUS_EVENT = "clowers://connection-status";
const RUNTIME_EVENT = "clowers://runtime-event";

interface ConnectionStatus {
  connected: boolean;
  clientCount: number;
}

function App() {
  const [connected, setConnected] = useState(false);
  const [recording, setRecording] = useState(false);
  const [changingRecording, setChangingRecording] = useState(false);
  const [events, setEvents] = useState<RuntimeEvent[]>([]);
  const eventListRef = useRef<HTMLOListElement>(null);
  const journey = useMemo(() => buildJourney(events), [events]);

  useEffect(() => {
    let disposed = false;
    let unlisteners: UnlistenFn[] = [];

    void Promise.all([
      listen<ConnectionStatus>(CONNECTION_STATUS_EVENT, ({ payload }) => {
        setConnected(payload.connected);

        if (!payload.connected) {
          setRecording(false);
        }
      }),
      listen<RuntimeEvent>(RUNTIME_EVENT, ({ payload }) => {
        setEvents((current) => [...current, payload]);
      }),
    ]).then((registered) => {
      if (disposed) {
        registered.forEach((unlisten) => unlisten());
      } else {
        unlisteners = registered;
      }
    });

    return () => {
      disposed = true;
      unlisteners.forEach((unlisten) => unlisten());
    };
  }, []);

  useEffect(() => {
    eventListRef.current?.scrollTo({
      top: eventListRef.current.scrollHeight,
      behavior: "smooth",
    });
  }, [journey.length]);

  async function startRecording() {
    setEvents([]);
    setChangingRecording(true);

    try {
      await invoke("start_recording");
      setRecording(true);
    } finally {
      setChangingRecording(false);
    }
  }

  async function stopRecording() {
    setChangingRecording(true);

    try {
      await invoke("stop_recording");
      setRecording(false);
    } finally {
      setChangingRecording(false);
    }
  }

  return (
    <div className="app-shell">
      <header className="app-header">
        <div>
          <p className="eyebrow">Runtime observer</p>
          <h1>Clowers</h1>
        </div>

        <div className="connection" aria-label="Collector connection status">
          <span
            className={`status-dot ${connected ? "status-dot-connected" : ""}`}
            aria-hidden="true"
          />
          <span>
            <strong>{connected ? "Connected" : "Waiting"}</strong>
            <small>{connected ? "Instrumented app online" : "No target connected"}</small>
          </span>
        </div>
      </header>

      <main>
        <section className="toolbar" aria-label="Recording controls">
          <div>
            <div className="section-title">
              <h2>Execution journey</h2>
              {recording && (
                <span className="live-indicator">
                  <span aria-hidden="true" /> Live
                </span>
              )}
            </div>
            <p>
              {journey.length === 0
                ? "Follow the observed application as it moves through instrumented code."
                : `${journey.length} observed ${journey.length === 1 ? "step" : "steps"} in this recording.`}
            </p>
          </div>

          <div className="actions">
            <button
              className="button button-secondary"
              type="button"
              disabled={!recording || changingRecording}
              onClick={stopRecording}
            >
              Stop recording
            </button>
            <button
              className="button button-primary"
              type="button"
              disabled={!connected || recording || changingRecording}
              onClick={startRecording}
            >
              Start recording
            </button>
          </div>
        </section>

        <section className="event-panel" aria-label="Runtime event list">
          {journey.length === 0 ? (
            <div className="empty-state">
              <p className="empty-title">No runtime events yet</p>
              <p>{emptyStateMessage(connected, recording)}</p>
            </div>
          ) : (
            <ol className="event-list" ref={eventListRef}>
              {journey.map(({ event, kind, depth, durationMicros }, index) => (
                <li
                  className={`event-row event-row-${kind} ${
                    recording && index === journey.length - 1
                      ? "event-row-current"
                      : ""
                  }`}
                  key={`${event.session_id}-${event.sequence}`}
                  style={{ "--depth": depth } as CSSProperties}
                >
                  <time>{formatTimestamp(event.timestamp_unix_micros)}</time>
                  <div className="event-route">
                    <span className="route-node" aria-hidden="true">
                      <span />
                    </span>
                    <div className="event-card">
                      <div className="event-description">
                        <span className="event-verb">{journeyVerb(kind)}</span>
                        <code>{event.name}</code>
                        {durationMicros !== undefined && (
                          <span className="duration">
                            {formatDuration(durationMicros)}
                          </span>
                        )}
                      </div>
                      {event.file && (
                        <span className="event-source">
                          {event.file}
                          {event.line ? `:${event.line}` : ""}
                        </span>
                      )}
                    </div>
                  </div>
                </li>
              ))}
            </ol>
          )}
        </section>
      </main>
    </div>
  );
}

function emptyStateMessage(connected: boolean, recording: boolean) {
  if (!connected) return "Connect an instrumented application to begin.";
  if (recording) return "Waiting for the application to emit an event.";
  return "Start recording to capture runtime events.";
}

function journeyVerb(kind: JourneyEntryKind) {
  switch (kind) {
    case "function_entered":
      return "entered";
    case "function_exited":
      return "returned from";
    case "error":
      return "error in";
    case "runtime_event":
      return "event";
  }
}

function formatDuration(durationMicros: number) {
  const durationMillis = durationMicros / 1_000;
  return durationMillis < 1
    ? `${durationMicros} µs`
    : `${durationMillis.toFixed(durationMillis < 10 ? 1 : 0)} ms`;
}

function formatTimestamp(timestampUnixMicros: number) {
  const date = new Date(timestampUnixMicros / 1_000);
  const time = date.toLocaleTimeString([], {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
    hour12: false,
  });

  return `${time}.${date.getMilliseconds().toString().padStart(3, "0")}`;
}

export default App;
