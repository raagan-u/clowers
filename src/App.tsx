import { useEffect, useRef, useState } from "react";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import "./App.css";
import type { RuntimeEvent, RuntimeEventKind } from "./runtimeEvent";

const CONNECTION_STATUS_EVENT = "clowers://connection-status";
const RUNTIME_EVENT = "clowers://runtime-event";

interface ConnectionStatus {
  connected: boolean;
  clientCount: number;
}

function App() {
  const [connected, setConnected] = useState(false);
  const [recording, setRecording] = useState(false);
  const [events, setEvents] = useState<RuntimeEvent[]>([]);
  const recordingRef = useRef(false);

  useEffect(() => {
    let disposed = false;
    let unlisteners: UnlistenFn[] = [];

    void Promise.all([
      listen<ConnectionStatus>(CONNECTION_STATUS_EVENT, ({ payload }) => {
        setConnected(payload.connected);

        if (!payload.connected) {
          recordingRef.current = false;
          setRecording(false);
        }
      }),
      listen<RuntimeEvent>(RUNTIME_EVENT, ({ payload }) => {
        if (recordingRef.current) {
          setEvents((current) => [...current, payload]);
        }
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

  function startRecording() {
    setEvents([]);
    recordingRef.current = true;
    setRecording(true);
  }

  function stopRecording() {
    recordingRef.current = false;
    setRecording(false);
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
          {connected ? "Connected" : "Disconnected"}
        </div>
      </header>

      <main>
        <section className="toolbar" aria-label="Recording controls">
          <div>
            <h2>Runtime events</h2>
            <p>Events from the observed application will appear in order.</p>
          </div>

          <div className="actions">
            <button
              className="button button-secondary"
              type="button"
              disabled={!recording}
              onClick={stopRecording}
            >
              Stop recording
            </button>
            <button
              className="button button-primary"
              type="button"
              disabled={!connected || recording}
              onClick={startRecording}
            >
              Start recording
            </button>
          </div>
        </section>

        <section className="event-panel" aria-label="Runtime event list">
          {events.length === 0 ? (
            <div className="empty-state">
              <p className="empty-title">No runtime events yet</p>
              <p>{emptyStateMessage(connected, recording)}</p>
            </div>
          ) : (
            <ol className="event-list">
              {events.map((event) => (
                <li
                  className={`event-row event-row-${event.kind}`}
                  key={`${event.session_id}-${event.sequence}`}
                >
                  <time>{formatTimestamp(event.timestamp_unix_micros)}</time>
                  <span className="event-description">
                    {eventVerb(event.kind)} <code>{event.name}</code>
                  </span>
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

function eventVerb(kind: RuntimeEventKind) {
  switch (kind) {
    case "span_created":
      return "created";
    case "span_entered":
      return "entered";
    case "span_exited":
      return "exited";
    case "error":
      return "error in";
    case "event":
      return "event";
  }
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
