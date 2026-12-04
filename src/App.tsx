import "./App.css";

function App() {
  return (
    <div className="app-shell">
      <header className="app-header">
        <div>
          <p className="eyebrow">Runtime observer</p>
          <h1>Clowers</h1>
        </div>

        <div className="connection" aria-label="Collector connection status">
          <span className="status-dot" aria-hidden="true" />
          Disconnected
        </div>
      </header>

      <main>
        <section className="toolbar" aria-label="Recording controls">
          <div>
            <h2>Runtime events</h2>
            <p>Events from the observed application will appear in order.</p>
          </div>

          <div className="actions">
            <button className="button button-secondary" type="button" disabled>
              Stop recording
            </button>
            <button className="button button-primary" type="button" disabled>
              Start recording
            </button>
          </div>
        </section>

        <section className="event-panel" aria-label="Runtime event list">
          <div className="empty-state">
            <p className="empty-title">No runtime events yet</p>
            <p>Connect an instrumented application to begin.</p>
          </div>
        </section>
      </main>
    </div>
  );
}

export default App;
