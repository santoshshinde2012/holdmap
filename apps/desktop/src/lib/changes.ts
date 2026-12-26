/** What changed: names, ports and times only. */

export type ChangeKind = "port" | "agent" | "skill";

export interface ChangeEvent {
  at: number;
  at_ms?: number;
  kind?: ChangeKind;
  text: string;
  port?: number | null;
  name?: string | null;
  entryId?: string;
  entry_id?: string | null;
  agentId?: string;
  agent_id?: string | null;
}

export function changeKind(event: ChangeEvent): ChangeKind {
  if (event.kind) return event.kind;
  if (event.agentId || event.agent_id) return "agent";
  if (/skill/i.test(event.text)) return "skill";
  return "port";
}

export function relativeTime(at: number, now = Date.now()): string {
  const secs = Math.max(0, Math.round((now - at) / 1000));
  if (secs < 45) return "just now";
  if (secs < 3600) return `${Math.round(secs / 60)} min ago`;
  if (secs < 86400) return `${Math.round(secs / 3600)} h ago`;
  return `${Math.round(secs / 86400)} d ago`;
}

export function dayGroup(at: number, now = Date.now()): "Today" | "Earlier" {
  const a = new Date(at), b = new Date(now);
  return a.getFullYear() === b.getFullYear() && a.getMonth() === b.getMonth() && a.getDate() === b.getDate() ? "Today" : "Earlier";
}

export function normalizeChange(event: ChangeEvent): ChangeEvent {
  return {
    ...event,
    at: event.at ?? event.at_ms ?? Date.now(),
    kind: changeKind(event),
    entryId: event.entryId ?? event.entry_id ?? undefined,
    agentId: event.agentId ?? event.agent_id ?? undefined,
  };
}
