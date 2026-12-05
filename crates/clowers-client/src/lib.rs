use std::{
    collections::BTreeMap,
    error::Error,
    fmt,
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::{SystemTime, UNIX_EPOCH},
};

use clowers_protocol::{PROTOCOL_VERSION, RuntimeEvent, RuntimeEventKind};
use futures_util::SinkExt;
use serde_json::Value;
use tokio::{runtime, sync::mpsc};
use tokio_tungstenite::{connect_async, tungstenite::Message};
use tracing::{
    Event, Metadata, Subscriber,
    field::{Field, Visit},
    span::{Attributes, Id},
};
use tracing_subscriber::{
    Layer,
    layer::Context,
    prelude::*,
    registry::{LookupSpan, Registry},
    util::SubscriberInitExt,
};

const EVENT_BUFFER_CAPACITY: usize = 1_024;
pub const DEFAULT_COLLECTOR_ENDPOINT: &str = "ws://127.0.0.1:7331";

pub fn init() -> Result<(), InitError> {
    init_with_endpoint(DEFAULT_COLLECTOR_ENDPOINT)
}

pub fn init_with_endpoint(endpoint: impl Into<String>) -> Result<(), InitError> {
    let layer = ClowersLayer::connect(endpoint).map_err(InitError::Connect)?;

    Registry::default()
        .with(layer)
        .try_init()
        .map_err(|error| InitError::SetGlobalSubscriber(error.to_string()))
}

pub struct ClowersLayer {
    sender: EventSender,
    session_id: String,
    sequence: AtomicU64,
}

impl ClowersLayer {
    pub fn connect(endpoint: impl Into<String>) -> Result<Self, ConnectError> {
        let started_at = unix_timestamp_micros();

        Ok(Self {
            sender: EventSender::connect(endpoint)?,
            session_id: format!("{}-{started_at}", std::process::id()),
            sequence: AtomicU64::new(1),
        })
    }

    fn emit(
        &self,
        metadata: &Metadata<'_>,
        kind: RuntimeEventKind,
        span_id: Option<String>,
        parent_span_id: Option<String>,
        name: String,
        fields: BTreeMap<String, Value>,
    ) {
        let event = RuntimeEvent {
            protocol_version: PROTOCOL_VERSION,
            session_id: self.session_id.clone(),
            sequence: self.sequence.fetch_add(1, Ordering::Relaxed),
            timestamp_unix_micros: unix_timestamp_micros(),
            kind,
            span_id,
            parent_span_id,
            name,
            level: Some(metadata.level().as_str().into()),
            target: Some(metadata.target().into()),
            module_path: metadata.module_path().map(Into::into),
            file: metadata.file().map(Into::into),
            line: metadata.line(),
            fields,
        };

        let _ = self.sender.send(event);
    }
}

impl<S> Layer<S> for ClowersLayer
where
    S: Subscriber + for<'lookup> LookupSpan<'lookup>,
{
    fn on_new_span(&self, attributes: &Attributes<'_>, id: &Id, context: Context<'_, S>) {
        let metadata = attributes.metadata();
        let parent_span_id = attributes.parent().map(span_id).or_else(|| {
            attributes
                .is_contextual()
                .then(|| context.current_span().id().map(span_id))
                .flatten()
        });
        let mut visitor = JsonVisitor::default();
        attributes.record(&mut visitor);

        self.emit(
            metadata,
            RuntimeEventKind::SpanCreated,
            Some(span_id(id)),
            parent_span_id,
            metadata.name().into(),
            visitor.fields,
        );
    }

    fn on_enter(&self, id: &Id, context: Context<'_, S>) {
        let Some(span) = context.span(id) else {
            return;
        };
        let metadata = span.metadata();
        let parent_span_id = span.parent().map(|parent| span_id(&parent.id()));

        self.emit(
            metadata,
            RuntimeEventKind::SpanEntered,
            Some(span_id(id)),
            parent_span_id,
            metadata.name().into(),
            BTreeMap::new(),
        );
    }

    fn on_exit(&self, id: &Id, context: Context<'_, S>) {
        let Some(span) = context.span(id) else {
            return;
        };
        let metadata = span.metadata();
        let parent_span_id = span.parent().map(|parent| span_id(&parent.id()));

        self.emit(
            metadata,
            RuntimeEventKind::SpanExited,
            Some(span_id(id)),
            parent_span_id,
            metadata.name().into(),
            BTreeMap::new(),
        );
    }

    fn on_event(&self, event: &Event<'_>, context: Context<'_, S>) {
        let metadata = event.metadata();
        let (current_span_id, parent_span_id) = context
            .event_span(event)
            .map(|span| {
                (
                    Some(span_id(&span.id())),
                    span.parent().map(|parent| span_id(&parent.id())),
                )
            })
            .unwrap_or((None, None));
        let mut visitor = JsonVisitor::default();
        event.record(&mut visitor);
        let name = visitor
            .fields
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or_else(|| metadata.name())
            .to_owned();
        let kind = if *metadata.level() == tracing::Level::ERROR {
            RuntimeEventKind::Error
        } else {
            RuntimeEventKind::Event
        };

        self.emit(
            metadata,
            kind,
            current_span_id,
            parent_span_id,
            name,
            visitor.fields,
        );
    }
}

fn unix_timestamp_micros() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_micros()
        .try_into()
        .unwrap_or(u64::MAX)
}

fn span_id(id: &Id) -> String {
    id.into_u64().to_string()
}

#[derive(Default)]
struct JsonVisitor {
    fields: BTreeMap<String, Value>,
}

impl Visit for JsonVisitor {
    fn record_f64(&mut self, field: &Field, value: f64) {
        self.fields.insert(field.name().into(), Value::from(value));
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        self.fields.insert(field.name().into(), Value::from(value));
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;
        let value = if value <= MAX_SAFE_INTEGER {
            Value::from(value)
        } else {
            Value::from(value.to_string())
        };
        self.fields.insert(field.name().into(), value);
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        self.fields.insert(field.name().into(), Value::from(value));
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        self.fields.insert(field.name().into(), Value::from(value));
    }

    fn record_error(&mut self, field: &Field, value: &(dyn Error + 'static)) {
        self.fields
            .insert(field.name().into(), Value::from(value.to_string()));
    }

    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.fields
            .insert(field.name().into(), Value::from(format!("{value:?}")));
    }
}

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

                // The transport must not observe itself. Without a thread-local
                // no-op subscriber, WebSocket trace logs become Clowers events,
                // and sending those events produces yet more WebSocket logs.
                let no_subscriber =
                    tracing::Dispatch::new(tracing::subscriber::NoSubscriber::default());
                tracing::dispatcher::with_default(&no_subscriber, || {
                    runtime.block_on(run_sender(endpoint, events_rx, ready_tx));
                });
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

#[derive(Debug)]
pub enum InitError {
    Connect(ConnectError),
    SetGlobalSubscriber(String),
}

impl fmt::Display for InitError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Connect(error) => error.fmt(formatter),
            Self::SetGlobalSubscriber(error) => {
                write!(
                    formatter,
                    "failed to install Clowers tracing layer: {error}"
                )
            }
        }
    }
}

impl Error for InitError {}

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
        let recording = clowers_collector::RecordingState::default();
        recording.start();
        let collector = tokio::spawn(serve(listener, updates_tx, recording));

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
            CollectorUpdate::RuntimeEvent(Box::new(event))
        );

        drop(sender);
        assert_eq!(
            next_update(&mut updates_rx).await,
            CollectorUpdate::ClientDisconnected
        );

        collector.abort();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn tracing_layer_emits_span_lifecycle_and_events() {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("test listener should bind");
        let address = listener
            .local_addr()
            .expect("test listener should have an address");
        let (updates_tx, mut updates_rx) = mpsc::channel(16);
        let recording = clowers_collector::RecordingState::default();
        recording.start();
        let collector = tokio::spawn(serve(listener, updates_tx, recording));

        let layer =
            tokio::task::spawn_blocking(move || ClowersLayer::connect(format!("ws://{address}")))
                .await
                .expect("layer task should complete")
                .expect("layer should connect");

        assert_eq!(
            next_update(&mut updates_rx).await,
            CollectorUpdate::ClientConnected
        );

        let subscriber = Registry::default().with(layer);
        tracing::subscriber::with_default(subscriber, || {
            let process_order = tracing::info_span!("process_order", order_id = 42_u64);
            let _process_order_guard = process_order.enter();
            let validate_order = tracing::info_span!("validate_order");
            let validate_order_guard = validate_order.enter();

            tracing::info!(step = "validation", "validating order");
            tracing::error!(reason = "invalid address", "order rejected");

            drop(validate_order_guard);
        });

        let mut events = Vec::new();
        for _ in 0..8 {
            let CollectorUpdate::RuntimeEvent(event) = next_update(&mut updates_rx).await else {
                panic!("expected a runtime event");
            };
            events.push(*event);
        }

        assert_eq!(events[0].kind, RuntimeEventKind::SpanCreated);
        assert_eq!(events[0].name, "process_order");
        assert_eq!(events[0].fields.get("order_id"), Some(&Value::from(42)));
        assert_eq!(events[1].kind, RuntimeEventKind::SpanEntered);
        assert_eq!(events[2].kind, RuntimeEventKind::SpanCreated);
        assert_eq!(events[2].name, "validate_order");
        assert_eq!(events[2].parent_span_id, events[0].span_id);
        assert_eq!(events[3].kind, RuntimeEventKind::SpanEntered);
        assert_eq!(events[4].kind, RuntimeEventKind::Event);
        assert_eq!(events[4].span_id, events[2].span_id);
        assert_eq!(events[4].parent_span_id, events[0].span_id);
        assert_eq!(events[5].kind, RuntimeEventKind::Error);
        assert_eq!(events[6].kind, RuntimeEventKind::SpanExited);
        assert_eq!(events[7].kind, RuntimeEventKind::SpanExited);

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
