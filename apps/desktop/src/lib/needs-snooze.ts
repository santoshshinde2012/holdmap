/** Local snooze for Needs you. High items stay visible and say they are snoozed. */
import { prefGet, prefSet } from "./prefs";

const KEY = "needs.snooze";
const HOUR = 60 * 60 * 1000;

export type SnoozeUntil = number | "restart";

interface Store { [id: string]: SnoozeUntil }

function read(): Store {
  try { return JSON.parse(prefGet(KEY) ?? "{}") as Store; } catch { return {}; }
}

function write(store: Store) { prefSet(KEY, JSON.stringify(store)); }

export function snooze(id: string, until: SnoozeUntil) {
  const store = read();
  store[id] = until === "restart" ? "restart" : Date.now() + HOUR;
  write(store);
}

export function unsnooze(id: string) {
  const store = read();
  delete store[id];
  write(store);
}

export function snoozed(id: string, now = Date.now()): boolean {
  const until = read()[id];
  if (until == null) return false;
  if (until === "restart") return true;
  if (until <= now) { unsnooze(id); return false; }
  return true;
}

export function clearRestartSnoozes() {
  const store = read();
  for (const [id, until] of Object.entries(store)) if (until === "restart") delete store[id];
  write(store);
}
