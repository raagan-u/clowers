use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const PROTOCOL_VERSION: u16 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RuntimeEvent {
    pub protocol_version: u16,
    pub session_id: String,
    pub sequence: u64,
    pub timestamp_unix_micros: u64,
    pub kind: RuntimeEventKind,
    pub span_id: Option<String>,
    pub parent_span_id: Option<String>,
    pub name: String,
    pub level: Option<String>,
    pub target: Option<String>,
    pub module_path: Option<String>,
    pub file: Option<String>,
    pub line: Option<u32>,
    #[serde(default)]
    pub fields: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeEventKind {
    SpanCreated,
    SpanEntered,
    SpanExited,
    Event,
    Error,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_event_round_trips_through_json() {
        let event = RuntimeEvent {
            protocol_version: PROTOCOL_VERSION,
            session_id: "session-1".into(),
            sequence: 7,
            timestamp_unix_micros: 1_765_000_000_000_000,
            kind: RuntimeEventKind::SpanEntered,
            span_id: Some("42".into()),
            parent_span_id: Some("12".into()),
            name: "validate_order".into(),
            level: Some("INFO".into()),
            target: Some("demo::orders".into()),
            module_path: Some("demo::orders".into()),
            file: Some("src/orders.rs".into()),
            line: Some(24),
            fields: BTreeMap::from([("order_id".into(), Value::from(123))]),
        };

        let json = serde_json::to_string(&event).expect("event should serialize");
        let decoded: RuntimeEvent = serde_json::from_str(&json).expect("event should deserialize");

        assert_eq!(decoded, event);
        assert!(json.contains(r#""kind":"span_entered""#));
    }
}
