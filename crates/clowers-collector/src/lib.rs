use std::{
    io,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use clowers_protocol::{PROTOCOL_VERSION, RuntimeEvent};
use futures_util::StreamExt;
use tokio::{
    net::{TcpListener, TcpStream},
    sync::mpsc,
};
use tokio_tungstenite::{accept_async, tungstenite::Message};

pub const DEFAULT_COLLECTOR_ADDR: &str = "127.0.0.1:7331";

#[derive(Debug, Clone, PartialEq)]
pub enum CollectorUpdate {
    ClientConnected,
    RuntimeEvent(Box<RuntimeEvent>),
    ClientDisconnected,
}

#[derive(Clone, Default)]
pub struct RecordingState {
    recording: Arc<AtomicBool>,
}

impl RecordingState {
    pub fn start(&self) {
        self.recording.store(true, Ordering::Release);
    }

    pub fn stop(&self) {
        self.recording.store(false, Ordering::Release);
    }

    pub fn is_recording(&self) -> bool {
        self.recording.load(Ordering::Acquire)
    }
}

pub async fn serve(
    listener: TcpListener,
    updates: mpsc::Sender<CollectorUpdate>,
    recording: RecordingState,
) -> io::Result<()> {
    loop {
        let (stream, _) = listener.accept().await?;
        let updates = updates.clone();
        let recording = recording.clone();

        tokio::spawn(async move {
            handle_connection(stream, updates, recording).await;
        });
    }
}

async fn handle_connection(
    stream: TcpStream,
    updates: mpsc::Sender<CollectorUpdate>,
    recording: RecordingState,
) {
    let Ok(mut websocket) = accept_async(stream).await else {
        return;
    };

    if updates
        .send(CollectorUpdate::ClientConnected)
        .await
        .is_err()
    {
        return;
    }

    while let Some(message) = websocket.next().await {
        match message {
            Ok(Message::Text(payload)) => {
                let Ok(event) = serde_json::from_str::<RuntimeEvent>(&payload) else {
                    continue;
                };

                if recording.is_recording()
                    && event.protocol_version == PROTOCOL_VERSION
                    && updates
                        .send(CollectorUpdate::RuntimeEvent(Box::new(event)))
                        .await
                        .is_err()
                {
                    return;
                }
            }
            Ok(Message::Close(_)) | Err(_) => break,
            _ => {}
        }
    }

    let _ = updates.send(CollectorUpdate::ClientDisconnected).await;
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeMap, time::Duration};

    use clowers_protocol::{PROTOCOL_VERSION, RuntimeEventKind};
    use futures_util::SinkExt;
    use tokio::time::timeout;
    use tokio_tungstenite::{connect_async, tungstenite::Message};

    use super::*;

    #[tokio::test]
    async fn accepts_a_runtime_event_over_websocket() {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("test listener should bind");
        let address = listener
            .local_addr()
            .expect("test listener should have an address");
        let (updates_tx, mut updates_rx) = mpsc::channel(8);
        let recording = RecordingState::default();
        let server = tokio::spawn(serve(listener, updates_tx, recording.clone()));

        let (mut client, _) = connect_async(format!("ws://{address}"))
            .await
            .expect("client should connect");

        assert_eq!(
            next_update(&mut updates_rx).await,
            CollectorUpdate::ClientConnected
        );

        let event = runtime_event();
        send_event(&mut client, &event).await;
        assert!(
            timeout(Duration::from_millis(50), updates_rx.recv())
                .await
                .is_err(),
            "events outside a recording should be ignored"
        );

        recording.start();
        send_event(&mut client, &event).await;

        assert_eq!(
            next_update(&mut updates_rx).await,
            CollectorUpdate::RuntimeEvent(Box::new(event.clone()))
        );

        recording.stop();
        send_event(&mut client, &event).await;
        assert!(
            timeout(Duration::from_millis(50), updates_rx.recv())
                .await
                .is_err(),
            "events after a recording should be ignored"
        );

        client.close(None).await.expect("client should close");
        assert_eq!(
            next_update(&mut updates_rx).await,
            CollectorUpdate::ClientDisconnected
        );

        server.abort();
    }

    async fn send_event(
        client: &mut tokio_tungstenite::WebSocketStream<
            tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
        >,
        event: &RuntimeEvent,
    ) {
        client
            .send(Message::Text(
                serde_json::to_string(&event)
                    .expect("event should serialize")
                    .into(),
            ))
            .await
            .expect("event should send");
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
            session_id: "test-session".into(),
            sequence: 1,
            timestamp_unix_micros: 1_765_000_000_000_000,
            kind: RuntimeEventKind::SpanEntered,
            span_id: Some("1".into()),
            parent_span_id: None,
            name: "process_order".into(),
            level: Some("INFO".into()),
            target: Some("demo".into()),
            module_path: Some("demo".into()),
            file: Some("src/main.rs".into()),
            line: Some(10),
            fields: BTreeMap::new(),
        }
    }
}
