export type RuntimeEventKind =
  | "span_created"
  | "span_entered"
  | "span_exited"
  | "event"
  | "error";

export interface RuntimeEvent {
  protocol_version: number;
  session_id: string;
  sequence: number;
  timestamp_unix_micros: number;
  kind: RuntimeEventKind;
  span_id: string | null;
  parent_span_id: string | null;
  name: string;
  level: string | null;
  target: string | null;
  module_path: string | null;
  file: string | null;
  line: number | null;
  fields: Record<string, unknown>;
}
