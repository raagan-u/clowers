use std::{error::Error, fmt, thread};

use clowers_protocol::RuntimeEvent;
use futures_util::SinkExt;
use tokio::{runtime, sync::mpsc};
use tokio_tungstenite::{connect_async, tungstenite::Message};

const EVENT_BUFFER_CAPACITY: usize = 1_024;

#[derive(Clone)]
pub struct EventSender {
    events: mpsc::Sender<RuntimeEvent>,
}

impl EventSender {
    pub fn connect(endpoint: impl Into<String>) -> Result<Self, ConnectError> {
        let endpoint = endpoint.into();
        let (events_tx, events_rx) = mpsc::channel(EVENT_BUFFER_CAPACITY);
        let (ready_tx, ready_rx) = std::sync::mpsc::sync_channel(1);

        thread::Builder::new()
            .name("clowers-event-sender".into())
            .spawn(move || {
                let runtime = match runtime::Builder::new_current_thread().enable_io().build() {
                    Ok(runtime) => runtime,
                    Err(error) => {
                        let _ = ready_tx.send(Err(error.to_string()));
                        return;
                    }
                };

                runtime.block_on(run_sender(endpoint, events_rx, ready_tx));
            })
            .map_err(|error| ConnectError(error.to_string()))?;

        ready_rx
            .recv()
            .map_err(|_| ConnectError("event sender stopped during startup".into()))?
            .map_err(ConnectError)?;

        Ok(Self { events: events_tx })
    }

    pub fn send(&self, event: RuntimeEvent) -> Result<(), SendError> {
        self.events.try_send(event).map_err(|error| match error {
            mpsc::error::TrySendError::Full(_) => SendError::BufferFull,
            mpsc::error::TrySendError::Closed(_) => SendError::Disconnected,
        })
    }
}

async fn run_sender(
    endpoint: String,
    mut events: mpsc::Receiver<RuntimeEvent>,
    ready: std::sync::mpsc::SyncSender<Result<(), String>>,
) {
    let (mut websocket, _) = match connect_async(&endpoint).await {
        Ok(connection) => connection,
        Err(error) => {
            let _ = ready.send(Err(error.to_string()));
            return;
        }
    };

    if ready.send(Ok(())).is_err() {
        return;
    }

    while let Some(event) = events.recv().await {
        let Ok(payload) = serde_json::to_string(&event) else {
            continue;
        };

        if websocket.send(Message::Text(payload.into())).await.is_err() {
            return;
        }
    }
}

#[derive(Debug)]
pub struct ConnectError(String);

impl fmt::Display for ConnectError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "failed to connect to Clowers collector: {}",
            self.0
        )
    }
}

impl Error for ConnectError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendError {
    BufferFull,
    Disconnected,
}

impl fmt::Display for SendError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BufferFull => write!(formatter, "Clowers event buffer is full"),
            Self::Disconnected => write!(formatter, "Clowers collector is disconnected"),
        }
    }
}

impl Error for SendError {}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeMap, time::Duration};

    use clowers_collector::{CollectorUpdate, serve};
    use clowers_protocol::{PROTOCOL_VERSION, RuntimeEventKind};
    use tokio::{net::TcpListener, sync::mpsc, time::timeout};

    use super::*;

    #[tokio::test(flavor = "multi_thread")]
    async fn sends_an_event_to_the_collector() {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("test listener should bind");
        let address = listener
            .local_addr()
            .expect("test listener should have an address");
        let (updates_tx, mut updates_rx) = mpsc::channel(8);
        let collector = tokio::spawn(serve(listener, updates_tx));

        let sender =
            tokio::task::spawn_blocking(move || EventSender::connect(format!("ws://{address}")))
                .await
                .expect("sender task should complete")
                .expect("sender should connect");

        assert_eq!(
            next_update(&mut updates_rx).await,
            CollectorUpdate::ClientConnected
        );

        let event = runtime_event();
        sender.send(event.clone()).expect("event should queue");

        assert_eq!(
            next_update(&mut updates_rx).await,
            CollectorUpdate::RuntimeEvent(event)
        );

        drop(sender);
        assert_eq!(
            next_update(&mut updates_rx).await,
            CollectorUpdate::ClientDisconnected
        );

        collector.abort();
    }

    async fn next_update(receiver: &mut mpsc::Receiver<CollectorUpdate>) -> CollectorUpdate {
        timeout(Duration::from_secs(1), receiver.recv())
            .await
            .expect("collector update should arrive")
            .expect("collector should remain connected")
    }

    fn runtime_event() -> RuntimeEvent {
        RuntimeEvent {
            protocol_version: PROTOCOL_VERSION,
            session_id: "client-test".into(),
            sequence: 1,
            timestamp_unix_micros: 1_765_000_000_000_000,
            kind: RuntimeEventKind::Event,
            span_id: None,
            parent_span_id: None,
            name: "order_received".into(),
            level: Some("INFO".into()),
            target: Some("demo".into()),
            module_path: Some("demo".into()),
            file: Some("src/main.rs".into()),
            line: Some(10),
            fields: BTreeMap::new(),
        }
    }
}
