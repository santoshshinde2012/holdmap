// The overview's view model: headline counts and the "needs you" list, with the agent each
// item belongs to. Every figure comes from the latest scan, agents report and opt-in
// configuration inventory; missing data stays null (shown as "scanning"), never zero.
import { accessHeadline } from "./agents";
import { configSummary, isUnpinned, launchLine, riskySettings, type ConfigSummary } from "./agent-config";
import { insightNeeds, type Insights } from "./analyzers";
import type { Agent, AgentsReport, PortEntry } from "./types";

export interface Overview {
  agents: number | null;
  devServers: number | null;
  ports: number | null;
  /** Listeners reachable from other machines (bound to all interfaces). */
  exposed: number | null;
  /** Exposed dev servers: the ones a person can usually stop. */
  exposedDev: number | null;
  /** Exposed listeners that are not dev servers (AirPlay, browsers, system services). */
  exposedOther: number | null;
  /** Configured MCP servers across inspected agents; null when none were inspected. */
  mcpConfigured: number | null;
  /** Of those, the ones an agent's process runs right now. */
  mcpRunning: number | null;
}

export type AttentionTarget = { view: "agents"; agentId: string } | { view: "list"; entryId: string };

/** A stop to review from the attention list; it always opens the plan first, never stops directly. */
export type AttentionStop = { kind: "entry"; entryId: string } | { kind: "agent"; agentId: string };

export interface AttentionItem {
  id: string;
  /** Present when stopping is the usual fix; the app shows the stop plan before anything happens. */
  stop?: AttentionStop;
  rule: "exposed" | "root" | "elevated" | "settings" | "unpinned" | "exposed-port" | "leftover" | "rising-ram" | "trust-changed" | "analyzer" | "worktree-collision" | "leftover-worktree" | "orphan-child" | "supply-chain" | "remote-mcp" | "repo-posture" | "ai-exposure" | "mcp-launch";
  severity: "high" | "medium";
  title: string;
  detail: string;
  target: AttentionTarget;
}

export function overview(entries: PortEntry[] | null, report: AgentsReport | null): Overview {
  const summaries = (report?.agents ?? []).map(configSummary).filter((s): s is ConfigSummary => !!s);
  return {
    agents: report ? report.agents.length : null,
    devServers: entries ? entries.filter((e) => e.is_dev).length : null,
    ports: entries ? entries.length : null,
    exposed: entries ? entries.filter((e) => e.exposure === "all_interfaces").length : null,
    exposedDev: entries ? entries.filter((e) => e.exposure === "all_interfaces" && e.is_dev).length : null,
    exposedOther: entries ? entries.filter((e) => e.exposure === "all_interfaces" && !e.is_dev).length : null,
    mcpConfigured: summaries.length ? summaries.reduce((n, s) => n + s.mcp, 0) : null,
    mcpRunning: summaries.length ? summaries.reduce((n, s) => n + s.running, 0) : null,
  };
}

function agentItems(agent: Agent): AttentionItem[] {
  const items: AttentionItem[] = [];
  const target: AttentionTarget = { view: "agents", agentId: agent.id };
  const open = agent.ports.filter((p) => p.exposure === "all_interfaces");
  if (open.length) {
    const ports = open.map((p) => `:${p.port}`).join(", ");
    items.push({ id: `exposed:${agent.id}`, rule: "exposed", severity: "high", stop: { kind: "agent", agentId: agent.id }, title: `${agent.name} is listening on all interfaces`, detail: `${ports} can be reached from other machines on your network.`, target });
  }
  const head = accessHeadline(agent);
  if (agent.access.root) items.push({ id: `root:${agent.id}`, rule: "root", severity: "high", title: `${agent.name} runs as root`, detail: "Everything it starts gets administrator rights.", target });
  else if (head.level === "elevated") items.push({ id: `elevated:${agent.id}`, rule: "elevated", severity: "medium", title: `${agent.name} has wider access than usual`, detail: `${head.text.replace(/: wider than usual$/, "")}: started with flags that skip approvals or the sandbox.`, target });
  for (const { setting, why } of riskySettings(agent)) {
    items.push({ id: `settings:${agent.id}:${setting.key}`, rule: "settings", severity: "medium", title: `${agent.name} ${why}`, detail: `${setting.key} = ${setting.value} in ${setting.source_path.split("/").slice(-2).join("/")}`, target });
  }
  const unpinned = (agent.capabilities?.mcp_servers ?? []).filter(isUnpinned);
  if (unpinned.length) {
    const list = unpinned.slice(0, 2).map((s) => `${s.name} (${launchLine(s)})`).join(", ");
    const more = unpinned.length > 2 ? ` and ${unpinned.length - 2} more` : "";
    items.push({ id: `unpinned:${agent.id}`, rule: "unpinned", severity: "medium", title: `${agent.name}: ${unpinned.length} MCP ${unpinned.length === 1 ? "server isn't" : "servers aren't"} pinned`, detail: `${list}${more} can change on the next launch.`, target });
  }
  return items;
}

/** Dev servers no agent started (shared by attention, the cards and the timeline). */
export function unownedDevServers(entries: PortEntry[] | null, report: AgentsReport | null): PortEntry[] {
  const owned = new Set((report?.agents ?? []).flatMap((a) => a.ports.map((p) => p.entry_id)));
  return (entries ?? []).filter((e) => e.is_dev && !owned.has(e.id));
}

const ORPHAN_SECS = 4 * 3600;
const LONG_RUNNING_SECS = 12 * 3600;
const RISING_RAM_SAMPLES = 3;
const RISING_RAM_SPAN_MS = 15 * 60 * 1000;

function humanDuration(secs: number): string {
  const d = Math.floor(secs / 86400), h = Math.floor((secs % 86400) / 3600), m = Math.floor((secs % 3600) / 60), s = secs % 60;
  if (d > 0) return `${d}d ${h}h`;
  if (h > 0) return `${h}h ${m}m`;
  if (m > 0) return `${m}m ${s}s`;
  return `${s}s`;
}

export interface TrustChange { id: string; name: string; kind: "skill" | "mcp"; agentId?: string | null }

/** Ports that agents own are reported once, on the agent; the rest are listed per port.
 *  Open medium-or-worse findings from approved analyzers add one item per agent. */
export function attention(entries: PortEntry[] | null, report: AgentsReport | null, insights: Insights | null = null, nowSecs = report?.taken_at_ms ? Math.floor(report.taken_at_ms / 1000) : Math.floor(Date.now() / 1000), changed: TrustChange[] = []): AttentionItem[] {
  const items = (report?.agents ?? []).flatMap(agentItems);
  for (const need of insightNeeds(insights, report)) {
    items.push({ id: need.id, rule: "analyzer", severity: need.severity, title: need.title, detail: need.detail, target: { view: "agents", agentId: need.agentId } });
  }
  for (const e of unownedDevServers(entries, report)) {
    if (e.exposure !== "all_interfaces") continue;
    items.push({ id: `exposed-port:${e.id}`, rule: "exposed-port", severity: "medium", stop: { kind: "entry", entryId: e.id }, title: `${e.label} on :${e.port} is open to the network`, detail: "Dev servers usually only need localhost.", target: { view: "list", entryId: e.id } });
  }
  const owned = new Set((report?.agents ?? []).flatMap((a) => a.ports.map((p) => p.entry_id)));
  for (const e of entries ?? []) {
    if (!e.is_dev) continue;
    const start = e.process?.start_time ?? 0;
    if (!start || nowSecs < start) continue;
    const age = nowSecs - start;
    const orphan = !owned.has(e.id);
    if (orphan && age >= ORPHAN_SECS) {
      items.push({ id: `leftover:${e.id}`, rule: "leftover", severity: age >= LONG_RUNNING_SECS ? "high" : "medium", stop: { kind: "entry", entryId: e.id }, title: `${e.label} on :${e.port} is still running after its agent exited`, detail: `Up for ${humanDuration(age)}. Review a stop if you no longer need it.`, target: { view: "list", entryId: e.id } });
    } else if (age >= LONG_RUNNING_SECS) {
      items.push({ id: `leftover:${e.id}`, rule: "leftover", severity: "medium", stop: { kind: "entry", entryId: e.id }, title: `${e.label} on :${e.port} has been running a long time`, detail: `Up for ${humanDuration(age)}. Review a stop if this server was left behind.`, target: { view: "list", entryId: e.id } });
    }
  }
  for (const row of report?.memory ?? []) {
    if (row.trend.direction !== "rising" || row.trend.samples.length < RISING_RAM_SAMPLES) continue;
    const first = row.trend.samples[0], last = row.trend.samples[row.trend.samples.length - 1];
    if (!first || !last || last.at_ms - first.at_ms < RISING_RAM_SPAN_MS) continue;
    const agent = report?.agents.find((a) => a.id === row.agent_id);
    if (!agent) continue;
    items.push({ id: `rising-ram:${agent.id}`, rule: "rising-ram", severity: "medium", title: `${agent.name} RAM is rising`, detail: row.trend.rule, target: { view: "agents", agentId: agent.id } });
  }
  for (const c of report?.worktrees?.collisions ?? []) {
    const entryId = c.entry_ids[0] ?? `tcp:${c.port}`;
    items.push({ id: `worktree-collision:${c.repo}:tcp:${c.port}`, rule: "worktree-collision", severity: "high", title: `${c.repo}: :${c.port} is claimed by worktrees ${c.worktrees.join(" and ")}`, detail: "Two checkouts of the same repository are competing for one port.", target: { view: "list", entryId }, stop: { kind: "entry", entryId } });
  }
  for (const w of report?.worktrees?.leftover ?? []) {
    const entryId = w.entry_ids[0] ?? w.worktree;
    items.push({ id: `leftover-worktree:${w.repo}:${w.worktree}`, rule: "leftover-worktree", severity: "high", title: `${w.repo} · ${w.worktree} still has servers after its agent exited`, detail: w.ports.length ? `Ports ${w.ports.map((p) => `:${p}`).join(", ")} are still held. Review a stop if you no longer need them.` : "Processes from that worktree are still running.", target: { view: "list", entryId }, stop: w.entry_ids[0] ? { kind: "entry", entryId: w.entry_ids[0] } : undefined });
  }
  for (const g of report?.orphans ?? []) {
    if (g.shared) continue;
    const entryId = g.entry_id ?? g.id;
    items.push({ id: g.id, rule: "orphan-child", severity: "high", title: `${g.children.length} leftover ${g.children.length === 1 ? "process" : "processes"} after the agent exited`, detail: `${g.children.slice(0, 3).map((c) => c.name).join(", ")} · RAM ${Math.round(g.memory_bytes / 1024 / 1024)} MiB · CPU ${Math.round(g.cpu_percent)}%. Review a stop if you no longer need them.`, target: { view: "list", entryId }, stop: g.entry_id ? { kind: "entry", entryId: g.entry_id } : undefined });
  }
  for (const l of report?.inventory?.launches ?? []) {
    if (!l.exposure) continue;
    const agentId = report?.agents.find((a) => l.launchers[0]?.startsWith(a.product))?.id ?? report?.agents[0]?.id ?? "unknown";
    items.push({ id: `supply:${l.runner}:${l.package}`, rule: "supply-chain", severity: "medium", title: `${l.runner} ${l.package} is a supply-chain exposure`, detail: `${l.exposure}. Who launches this: ${l.launchers.join("; ")}.`, target: { view: "agents", agentId } });
  }
  for (const row of report?.inventory?.remote ?? []) {
    const reasons: string[] = [];
    if (row.scheme === "http" && row.locality === "remote") reasons.push("plain HTTP to a remote host");
    if (row.legacy_sse) reasons.push("legacy HTTP+SSE (deprecated)");
    if (row.auth === "none" && row.locality === "remote") reasons.push("no auth header or OAuth field names");
    if (row.duplicate) reasons.push("the same endpoint is configured on more than one agent");
    if (!reasons.length) continue;
    const agentId = report?.agents.find((a) => a.product === row.agent)?.id ?? report?.agents[0]?.id ?? "unknown";
    items.push({ id: `remote-mcp:${row.agent}:${row.name}:${row.host}`, rule: "remote-mcp", severity: reasons.some((r) => r.includes("plain HTTP")) ? "high" : "medium", title: `${row.agent} · ${row.name} (${row.host})`, detail: `${reasons.join("; ")}.`, target: { view: "agents", agentId } });
  }
  for (const agent of report?.agents ?? []) {
    for (const signal of agent.capabilities?.posture ?? []) {
      const title = signal.kind === "hooks" ? `${agent.name} has repo-defined lifecycle hooks`
        : signal.kind === "mcp_auto_approve" ? `${agent.name} auto-approves project MCP servers`
        : signal.kind === "endpoint_override" ? `${agent.name} overrides an API endpoint in repo config`
        : `${agent.name} widens approvals in config`;
      const detail = signal.kind === "hooks"
        ? `${signal.count} hook event${signal.count === 1 ? "" : "s"} (${signal.names.join(", ")}). Command bodies are not shown.`
        : `${signal.names.join(", ")}${signal.repo_override ? " (repo override)" : ""}. Values are not shown.`;
      items.push({ id: `repo-posture:${agent.id}:${signal.kind}:${signal.source_path}`, rule: "repo-posture", severity: signal.kind === "auto_approve" ? "medium" : "high", title, detail, target: { view: "agents", agentId: agent.id } });
    }
    const names = new Map<string, Set<string>>();
    for (const server of agent.capabilities?.mcp_servers ?? []) {
      const scopes = names.get(server.name) ?? new Set<string>();
      scopes.add(server.scope);
      names.set(server.name, scopes);
      if (server.launch_risk) {
        items.push({ id: `mcp-launch:${agent.id}:${server.id}`, rule: "mcp-launch", severity: "high", title: `${agent.name} · ${server.name} uses a ${server.launch_risk} launch`, detail: `${server.scope} stdio server from ${server.source_path.split("/").slice(-2).join("/")}. The command body is not shown.`, target: { view: "agents", agentId: agent.id } });
      }
    }
    for (const [name, scopes] of names) {
      if (scopes.size > 1) items.push({ id: `mcp-launch:${agent.id}:${name}:shadow`, rule: "mcp-launch", severity: "medium", title: `${agent.name} · ${name} is defined in more than one scope`, detail: `The same MCP name appears as ${[...scopes].join(" and ")}.`, target: { view: "agents", agentId: agent.id } });
    }
  }
  for (const e of entries ?? []) {
    if (e.state !== "listen" && e.state !== "bound") continue;
    const text = `${e.label} ${e.process?.name ?? ""} ${e.framework?.name ?? ""}`.toLowerCase();
    const label = text.includes("ollama") || e.port === 11434 ? "Ollama"
      : text.includes("lm studio") || text.includes("lmstudio") ? "LM Studio"
      : text.includes("opencode") || e.port === 4096 ? "OpenCode"
      : text.includes("inspector") || e.port === 6274 || e.port === 6277 ? "MCP Inspector"
      : text.includes("mcp") && (text.includes("http") || text.includes("sse")) ? "MCP HTTP server"
      : null;
    if (!label) continue;
    const loopbackRisk = e.port === 4096 || e.port === 6274 || e.port === 6277;
    if (e.exposure === "loopback" && !loopbackRisk) continue;
    items.push({
      id: `ai-exposure:${e.id}`, rule: "ai-exposure",
      severity: e.exposure === "loopback" ? "medium" : "high",
      title: e.exposure === "loopback" ? `${label} on :${e.port} is a local agent control server` : `${label} on :${e.port} is reachable beyond this machine`,
      detail: e.exposure === "loopback" ? "Loopback does not stop another local process or a DNS-rebinding page from reaching this control port." : `Bound to ${e.addresses.join(", ")}. Local AI daemons and agent HTTP servers should stay on loopback.`,
      target: { view: "list", entryId: e.id },
      stop: { kind: "entry", entryId: e.id },
    });
  }
  for (const change of changed) {
    const kind = change.kind === "skill" ? "skill" : "MCP config";
    const agentId = change.agentId ?? report?.agents[0]?.id;
    items.push({ id: `trust-changed:${change.id}`, rule: "trust-changed", severity: "medium", title: `${change.name} ${kind} changed since you trusted it`, detail: "Review the change before trusting the new version.", target: agentId ? { view: "agents", agentId } : { view: "list", entryId: change.id } });
  }
  // Code-unit order, the same as the Rust rules (holdmap-core attention), so both lists match.
  return items.sort((a, b) => (a.severity === b.severity ? (a.title < b.title ? -1 : a.title > b.title ? 1 : 0) : a.severity === "high" ? -1 : 1));
}

export { ACCESS_LABEL } from "./agents";

/** The agent an attention item is about: its target agent, or the agent holding its port. */
export function attentionAgent(item: AttentionItem, report: AgentsReport | null): string | null {
  if (item.target.view === "agents") return item.target.agentId;
  const entryId = item.target.entryId;
  return report?.agents.find((a) => a.ports.some((p) => p.entry_id === entryId))?.id ?? null;
}

/** "Needs you" titles by the agent each item belongs to; items about the agent itself come first. */
export function needsByAgent(items: readonly AttentionItem[], report: AgentsReport | null): Map<string, string[]> {
  const out = new Map<string, string[]>();
  const ordered = [...items].sort((a, b) => Number(b.target.view === "agents") - Number(a.target.view === "agents"));
  for (const item of ordered) {
    const id = attentionAgent(item, report);
    if (id) out.set(id, [...(out.get(id) ?? []), item.title]);
  }
  return out;
}
