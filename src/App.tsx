import {
  useEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
} from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import "./App.css";
import { buildJourney, type JourneyEntryKind } from "./journey";
import type { RuntimeEvent } from "./runtimeEvent";

const CONNECTION_STATUS_EVENT = "clowers://connection-status";
const RUNTIME_EVENT = "clowers://runtime-event";

interface ConnectionStatus {
  connected: boolean;
  clientCount: number;
}

interface RepositoryContext {
  name: string;
  path: string;
  currentBranch: string | null;
  isDirty: boolean;
}

function App() {
  const [connected, setConnected] = useState(false);
  const [recording, setRecording] = useState(false);
  const [changingRecording, setChangingRecording] = useState(false);
  const [events, setEvents] = useState<RuntimeEvent[]>([]);
  const [repository, setRepository] = useState<RepositoryContext | null>(null);
  const [repositoryError, setRepositoryError] = useState<string | null>(null);
  const [choosingRepository, setChoosingRepository] = useState(false);
  const [refreshingRepository, setRefreshingRepository] = useState(false);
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
    setChangingRecording(true);
    setRepositoryError(null);

    try {
      if (repository) {
        try {
          await inspectRepository(repository.path);
        } catch (error) {
          setRepositoryError(readableError(error));
          return;
        }
      }

      setEvents([]);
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

  async function chooseRepository() {
    setChoosingRepository(true);
    setRepositoryError(null);

    try {
      const selectedPath = await open({
        directory: true,
        multiple: false,
        title: "Choose a Git repository",
      });

      if (typeof selectedPath !== "string") return;

      await inspectRepository(selectedPath);
    } catch (error) {
      setRepositoryError(readableError(error));
    } finally {
      setChoosingRepository(false);
    }
  }

  async function refreshRepository() {
    if (!repository) return;

    setRefreshingRepository(true);
    setRepositoryError(null);

    try {
      await inspectRepository(repository.path);
    } catch (error) {
      setRepositoryError(readableError(error));
    } finally {
      setRefreshingRepository(false);
    }
  }

  async function inspectRepository(path: string) {
    const context = await invoke<RepositoryContext>("inspect_repository", {
      path,
    });
    setRepository(context);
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
        <section className="repository-panel" aria-label="Repository context">
          <div className="repository-copy">
            <p className="eyebrow">Repository context</p>
            {repository ? (
              <>
                <div className="repository-title">
                  <h2>{repository.name}</h2>
                  <span
                    className={`worktree-state ${
                      repository.isDirty ? "worktree-state-dirty" : ""
                    }`}
                  >
                    {repository.isDirty ? "Uncommitted changes" : "Clean"}
                  </span>
                </div>
                <div className="repository-details">
                  <span>
                    Branch <code>{repository.currentBranch ?? "Detached HEAD"}</code>
                  </span>
                  <span className="repository-path" title={repository.path}>
                    {repository.path}
                  </span>
                </div>
                <p className="repository-scope">
                  <strong>Display-only context.</strong> Runtime events are not yet
                  matched to this repository; any connected instrumented application
                  may contribute events.
                </p>
              </>
            ) : (
              <>
                <h2>No repository selected</h2>
                <p>Choose a Git repository to display beside observed runtime events.</p>
              </>
            )}
            {repositoryError && (
              <p className="repository-error" role="alert">
                {repositoryError}
              </p>
            )}
          </div>

          <div className="repository-actions">
            {repository && (
              <button
                className="button button-secondary"
                type="button"
                disabled={
                  recording ||
                  changingRecording ||
                  choosingRepository ||
                  refreshingRepository
                }
                onClick={refreshRepository}
              >
                {refreshingRepository ? "Refreshing…" : "Refresh"}
              </button>
            )}
            <button
              className="button button-secondary repository-button"
              type="button"
              disabled={
                recording ||
                changingRecording ||
                choosingRepository ||
                refreshingRepository
              }
              onClick={chooseRepository}
            >
              {choosingRepository
                ? "Choosing…"
                : repository
                  ? "Change repository"
                  : "Choose repository"}
            </button>
          </div>
        </section>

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
              disabled={
                !connected ||
                recording ||
                changingRecording ||
                refreshingRepository ||
                choosingRepository
              }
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

function readableError(error: unknown) {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  return "Clowers could not inspect the selected repository.";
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
