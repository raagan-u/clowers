import type { RuntimeEvent } from "./runtimeEvent";

export type JourneyEntryKind =
  | "function_entered"
  | "function_exited"
  | "runtime_event"
  | "error";

export interface JourneyEntry {
  event: RuntimeEvent;
  kind: JourneyEntryKind;
  depth: number;
  durationMicros?: number;
}

export function buildJourney(events: RuntimeEvent[]): JourneyEntry[] {
  const parents = new Map<string, string | null>();
  const depths = new Map<string, number>();
  const enteredAt = new Map<string, number>();
  const journey: JourneyEntry[] = [];

  for (const event of events) {
    if (event.span_id && event.kind === "span_created") {
      parents.set(event.span_id, event.parent_span_id);
      depths.set(event.span_id, spanDepth(event.span_id, parents, depths));
      continue;
    }

    const depth = event.span_id
      ? spanDepth(event.span_id, parents, depths)
      : 0;

    if (event.kind === "span_entered") {
      if (event.span_id) {
        enteredAt.set(event.span_id, event.timestamp_unix_micros);
      }
      journey.push({ event, kind: "function_entered", depth });
      continue;
    }

    if (event.kind === "span_exited") {
      const startedAt = event.span_id ? enteredAt.get(event.span_id) : undefined;
      journey.push({
        event,
        kind: "function_exited",
        depth,
        durationMicros:
          startedAt === undefined
            ? undefined
            : event.timestamp_unix_micros - startedAt,
      });
      continue;
    }

    journey.push({
      event,
      kind: event.kind === "error" ? "error" : "runtime_event",
      depth: event.span_id ? depth + 1 : depth,
    });
  }

  return journey;
}

function spanDepth(
  spanId: string,
  parents: Map<string, string | null>,
  depths: Map<string, number>,
): number {
  const knownDepth = depths.get(spanId);
  if (knownDepth !== undefined) return knownDepth;

  const parentId = parents.get(spanId);
  const depth = parentId ? spanDepth(parentId, parents, depths) + 1 : 0;
  depths.set(spanId, depth);
  return depth;
}
