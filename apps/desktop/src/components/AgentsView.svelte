<script lang="ts">
  // The agents map: every AI coding agent and developer tool running here, with C4-style zoom
  // over the same observed report (this computer, shared footprint, one source tree). A rail of
  // cards on the left and a column graph of connected nodes on the right.
  import { SvelteFlow, Background, Controls, type NodeTypes, type EdgeTypes } from "@xyflow/svelte";
  import { noun, plural } from "../lib/plural";
  import "@xyflow/svelte/dist/style.css";
  import AgentCard from "./agents/AgentCard.svelte";
  import AgentDetails from "./agents/AgentDetails.svelte";
  import RevealNode from "./graph/RevealNode.svelte";
  import AgentNode from "./agents/AgentNode.svelte";
  import FootNode from "./agents/FootNode.svelte";
  import HeaderNode from "./agents/HeaderNode.svelte";
  import FootEdge from "./agents/FootEdge.svelte";
  import FitOnChange from "./graph/FitOnChange.svelte";
  import AutoMiniMap from "./graph/AutoMiniMap.svelte";
  import Icon from "./Icon.svelte";
  import AgentFlowView from "./agents/flow/AgentFlowView.svelte";
  import FolderActions from "./FolderActions.svelte";
  import type { AgentFlowProps } from "../lib/agent-flow/model";
  import { FIT_MIN_ZOOM, FIT_PADDING } from "../lib/flow";
  import { filterAgents } from "../lib/agents";
  import { agentColor, layoutPicture, pictureGraph, scopeToAgent, signature, toFootFlow, type FootFlowEdge, type FootFlowNode, type FootNode as FNode, type Picture, type Positions } from "../lib/agent-picture";
  import type { AgentsReport, PortEntry } from "../lib/types";
  import { prefGet, prefGetBoolean, prefSet } from "../lib/prefs";
  import { onDestroy, tick, untrack } from "svelte";
  import { currentFolderOwner, preferredFolderOwner, resolveFolderTarget, type FolderTarget } from "../lib/folders";
  import { isComposingKey } from "../lib/keyboard";
  import { ActionPill, Button, SegmentedControl } from "./ui";
  import { fleetMemory } from "../lib/agent-memory";
  import { humanBytes } from "../lib/format";

  let {
    report,
    query = "",
    entries,
    selectedAgent,
    selectedEntry = null,
    dark,
    reduced,
    section = $bindable("overview"),
    flowSource = $bindable("connections"),
    picture = $bindable<Picture>("context"),
    projectReady = $bindable(false),
    projectCaption = $bindable(""),
    onselectagent,
    onentry,
    onreveal,
    oneditor,
    onstop,
    onstopall,
    platform,
    capabilitiesLoading = false,
    capabilitiesError = null,
    onrefreshcapabilities,
    oninventory,
    inventory = false,
    onsettings,
    ...flowProps
  }: {
    /** null while the first report loads. */
    report: AgentsReport | null;
    query?: string;
    entries: PortEntry[];
    selectedAgent: string | null;
    /** The port open in the details pane, highlighted when it's on the map. */
    selectedEntry?: string | null;
    dark: boolean;
    reduced: boolean;
    section?: "overview" | "flow" | "capabilities" | "insights";
    flowSource?: "connections" | "calls";
    picture?: Picture;
    projectReady?: boolean;
    projectCaption?: string;
    onselectagent: (id: string | null) => void;
    onentry: (e: PortEntry) => void;
    onreveal: (agentId: string, path: string) => void | Promise<void | boolean>;
    oneditor: (agentId: string, path: string) => void | Promise<void | boolean>;
    onstop: (e: PortEntry, agentId: string) => void;
    onstopall: (agentId: string) => void;
    /** Opt in to reading every agent's configuration files. */
    oninventory?: () => void;
    /** Local computer platform; remote-view paths still use the native local action boundary. */
    platform?: string;
    capabilitiesLoading?: boolean;
    capabilitiesError?: string | null;
    onrefreshcapabilities?: () => void;
    /** Whether the opt-in inventory is on. */
    inventory?: boolean;
    /** Open Settings at Analyzers. */
    onsettings?: () => void;
  } & AgentFlowProps = $props();

  $effect(() => { if (section !== "flow") untrack(() => flowProps.onflowmodechange?.("overview")); });

  // The inventory workspace is optional: Overview never fetches this module.
  let CapabilityWorkspace = $state<typeof import("./agents/AgentCapabilitiesView.svelte").default | null>(null);
  let capabilityChunkLoading = $state(false);
  let capabilityChunkError = $state(false);
  let disposed = false;
  onDestroy(() => { disposed = true; });
  async function loadCapabilityWorkspace() {
    if (disposed || CapabilityWorkspace || capabilityChunkLoading) return;
    capabilityChunkError = false;
    capabilityChunkLoading = true;
    try {
      const module = await import("./agents/AgentCapabilitiesView.svelte");
      // Leaving the section may finish caching the module, but never navigates
      // back or starts inventory reads. A destroyed view receives no updates.
      if (!disposed) CapabilityWorkspace = module.default;
    } catch {
      if (!disposed) capabilityChunkError = true;
    } finally {
      if (!disposed) capabilityChunkLoading = false;
    }
  }
  $effect(() => {
    if (section === "capabilities") untrack(() => {
      if (!capabilityChunkError) void loadCapabilityWorkspace();
    });
  });

  // The Security workspace is optional too: it loads when its tab opens.
  let SecurityWorkspace = $state<typeof import("./analyzers/InsightsWorkspace.svelte").default | null>(null);
  let securityChunkError = $state(false);
  async function loadSecurityWorkspace() {
    if (disposed || SecurityWorkspace) return;
    securityChunkError = false;
    try {
      const module = await import("./analyzers/InsightsWorkspace.svelte");
      if (!disposed) SecurityWorkspace = module.default;
    } catch {
      if (!disposed) securityChunkError = true;
    }
  }
  $effect(() => { if (section === "insights") untrack(() => { if (!securityChunkError) void loadSecurityWorkspace(); }); });

  let recent = $state(prefGet("agents.recent") !== "0");
  $effect(() => prefSet("agents.recent", recent ? "1" : "0"));
  $effect(() => prefSet("agents.picture", picture));
  /** Source tree shown in the Project picture; set by picking a folder. Not persisted (paths change). */
  let projectPath = $state<string | null>(null);
  $effect(() => { projectReady = !!projectPath; });
  let rail = $state(prefGetBoolean("agents.rail", true));
  $effect(() => prefSet("agents.rail", rail ? "1" : "0"));
  let widgets = $state(prefGetBoolean("agents.widgets", true));
  $effect(() => prefSet("agents.widgets", widgets ? "1" : "0"));
  let hover = $state<string | null>(null);
  /** A folder / host picked on the map (agents and ports select through the app). */
  let picked = $state<string | null>(null);
  let folderTarget = $state.raw<FolderTarget | null>(null);
  let folderOwnerName = $state("");
  const folderOwner = $derived(currentFolderOwner(report, folderTarget));

  function openFolder(path: string, preferredAgentId = selectedAgent) {
    const target = resolveFolderTarget(report, path, preferredAgentId);
    if (!target) return;
    folderOwnerName = currentFolderOwner(report, target)?.name ?? "Agent";
    folderTarget = target;
  }

  const nodeTypes: NodeTypes = { agent: AgentNode, foot: FootNode, header: HeaderNode } as unknown as NodeTypes;
  const edgeTypes: EdgeTypes = { foot: FootEdge } as unknown as EdgeTypes;

  const visibleAgents = $derived(report ? filterAgents(report.agents, query) : []);
  const agentIds = $derived(report?.agents.map((a) => a.id) ?? []);
  const graph = $derived.by(() => {
    if (!report) return null;
    const full = pictureGraph({ ...report, agents: visibleAgents }, picture, { recent, folder: projectPath });
    return selectedAgent && full.nodes.some((n) => n.id === selectedAgent) ? scopeToAgent(full, selectedAgent) : full;
  });
  const sig = $derived(graph ? signature(graph) : "");
  // Re-layout only when the structure changes, so refreshes don't make nodes jump.
  const cache: { sig: string; pos: Positions } = { sig: "", pos: new Map() };
  const positions = $derived.by(() => {
    if (!graph) return new Map() as Positions;
    if (sig !== cache.sig) {
      cache.pos = layoutPicture(graph);
      cache.sig = sig;
    }
    return cache.pos;
  });
  const projectLabel = $derived(graph?.nodes.find((n) => n.kind === "folder" && n.path === projectPath)?.label ?? projectPath?.split(/[/\\]/).pop() ?? "this project");
  $effect(() => { projectCaption = projectPath ? projectLabel : ""; });
  const entryNode = $derived(selectedEntry && graph?.nodes.some((n) => n.id === `port:${selectedEntry}`) ? `port:${selectedEntry}` : null);
  const chosen = $derived([picked, entryNode, selectedAgent].find((id) => id && graph?.nodes.some((n) => n.id === id)) ?? null);
  const flow = $derived.by(() => {
    if (!graph) return { nodes: [] as FootFlowNode[], edges: [] as FootFlowEdge[] };
    return toFootFlow(graph, positions, { focus: graph.nodes.some((n) => n.id === hover) ? hover : chosen, selectedId: chosen, agentIds });
  });
  let nodes = $state.raw<FootFlowNode[]>([]);
  let edges = $state.raw<FootFlowEdge[]>([]);
  $effect(() => { nodes = flow.nodes; edges = flow.edges; });

  function activate(n: FNode | undefined) {
    if (!n || n.kind === "header") return;
    if (n.kind === "agent") { pick(n.id); return; }
    if (n.kind === "tool") { picked = n.id; onselectagent(n.owners[0] ?? null); return; }
    if (n.kind === "machine") { picked = n.id; return; }
    if (n.kind === "folder" && n.path) {
      const again = picked === n.id || (picture === "project" && projectPath === n.path);
      projectPath = n.path;
      picked = n.id;
      if (picture !== "project") { picture = "project"; return; }
      if (again) openFolder(n.path, preferredFolderOwner(n.owners, selectedAgent));
      return;
    }
    const e = n.entryId ? entries.find((x) => x.id === n.entryId) : undefined;
    if (e) { picked = null; onentry(e); return; }
    picked = picked === n.id ? null : n.id;
  }
  /** The selected agent's full details, next to the map (any picture). */
  /** The picked agent and everything it touches, when the map still shows the rest of the machine.
   *  A selected agent's own picture is already only those nodes, so the camera fits all of it. */
  const near = $derived.by(() => {
    const id = selectedAgent;
    if (!id || !graph) return [];
    const agents = graph.nodes.filter((n) => n.kind === "agent");
    if (agents.length === 1 && agents[0].id === id) return [];
    return [...new Set([id, ...graph.edges.filter((e) => e.from === id || e.to === id).flatMap((e) => [e.from, e.to])])];
  });
  const selectedInfo = $derived(report?.agents.find((a) => a.id === selectedAgent) ?? null);
  let compareIds = $state<string[]>([]);
  const compared = $derived((report?.agents ?? []).filter((a) => compareIds.includes(a.id)));
  const selectedInfoId = $derived(selectedInfo?.id ?? null);
  let detailsView = $state<{ focusHeading: () => void } | undefined>();
  let detailsOpener: HTMLElement | null = null;
  /** Select an agent from any surface and reveal its details; the panel takes focus only when asked. */
  function pick(id: string, focusDetails = false) {
    picked = null;
    detailsOpener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    onselectagent(id);
    if (focusDetails) queueMicrotask(() => detailsView?.focusHeading());
  }
  // Opened from Home or ⌘K, the view switch drops focus on the page: give it to the details.
  $effect(() => {
    if (!detailsView || !selectedInfoId) return;
    void tick().then(() => { if (!document.activeElement?.closest(".agents-wrap, [role=dialog]")) detailsView?.focusHeading(); });
  });
  function closeDetails() {
    const at = visibleAgents.findIndex((x) => x.id === selectedAgent);
    onselectagent(null);
    const back = detailsOpener;
    detailsOpener = null;
    if (back?.isConnected && back !== document.body) back.focus({ preventScroll: true });
    // No opener on this view: return to the agent's own card in the list.
    else if (at >= 0) void tick().then(() => document.querySelectorAll<HTMLElement>("#agents-overview .rail .card > .head")[at]?.focus({ preventScroll: true }));
  }
  function detailsKey(ev: KeyboardEvent) {
    if (ev.key !== "Escape" || isComposingKey(ev)) return;
    ev.preventDefault();
    ev.stopPropagation();
    closeDetails();
  }
  const byId = (id: string | null | undefined) => (id ? graph?.nodes.find((n) => n.id === id) : undefined);
  // Enter / Space on a focused map node does what a click does.
  function onkeydown(ev: KeyboardEvent) {
    if (isComposingKey(ev) || ev.altKey || ev.ctrlKey || ev.metaKey) return;
    // ↑/↓ on a focused card moves the shared selection and focus to the next card.
    if ((ev.key === "ArrowDown" || ev.key === "ArrowUp") && (ev.target as HTMLElement | null)?.matches?.(".rail .card > .head")) {
      const at = visibleAgents.findIndex((x) => x.id === selectedAgent);
      const next = visibleAgents[Math.min(visibleAgents.length - 1, Math.max(0, at + (ev.key === "ArrowDown" ? 1 : -1)))];
      ev.preventDefault();
      ev.stopPropagation();
      if (!next) return;
      pick(next.id);
      const index = visibleAgents.indexOf(next);
      void tick().then(() => document.querySelectorAll<HTMLElement>("#agents-overview .rail .card > .head")[index]?.focus());
      return;
    }
    if (ev.repeat || (ev.key !== "Enter" && ev.key !== " ")) return;
    const el = (ev.target as HTMLElement | null)?.closest?.(".svelte-flow__node") as HTMLElement | null;
    if (!el) return;
    ev.preventDefault();
    ev.stopPropagation();
    activate(byId(el.dataset.id));
  }

  const stats = $derived(report ? {
    agents: graph?.nodes.filter((n) => n.kind === "agent").length ?? visibleAgents.length,
    folders: graph?.nodes.filter((n) => n.kind === "folder").length ?? 0,
    ports: graph?.nodes.filter((n) => n.kind === "port" || n.kind === "service").length ?? 0,
    hosts: graph?.nodes.filter((n) => n.kind === "remote").length ?? 0,
    omittedLinks: picture === "footprint" ? visibleAgents.filter((a) => graph?.nodes.some((n) => n.id === a.id)).reduce((s, a) => s + a.more_links, 0) : 0,
  } : null);
  /** The map is this agent's picture: the selected agent is one of the nodes. */
  const agentPicture = $derived(!!selectedInfo && !!graph?.nodes.some((n) => n.id === selectedInfo.id));
  const legend = $derived(
    picture === "context"
      ? (agentPicture
        ? [["agent", "Agent", "bot"], ["remote", "Remote host", "globe"]]
        : [["machine", "This computer", "monitor"], ["agent", "Agent", "bot"], ["remote", "Remote host", "globe"]]) as [string, string, string][]
      : [
          ["agent", "Agent", "bot"],
          ["folder", picture === "project" ? "This project" : "Folder", "folder"],
          ["tool", "MCP server", "plug"],
          ["port", "Port it serves", "server"],
          ["service", "Service it uses", "plug"],
          ["remote", "Remote host", "globe"],
        ] as [string, string, string][],
  );
  const pictureHint = $derived(
    agentPicture && selectedInfo
      ? picture === "context"
        ? `${selectedInfo.name}: this agent and the systems it talks to.`
        : picture === "project"
          ? `${selectedInfo.name} in ${projectLabel}: its ports, tools and hosts in this source tree.`
          : `${selectedInfo.name}: its folders, tools, ports and hosts.`
      : picture === "context"
        ? "Context — this computer, the agents on it, and systems they talk to. Open Footprint for folders and ports."
        : picture === "project"
          ? `Components in ${projectLabel} — click the folder again for Reveal / Editor.`
          : "Containers — click a folder to zoom into that source tree.",
  );
  const fleet = $derived(fleetMemory(report ? { ...report, agents: visibleAgents, memory: report.memory?.filter((row) => visibleAgents.some((agent) => agent.id === row.agent_id)) } : null));
  const colorOf = (id: string) => (graph ? agentColor(graph, id, agentIds) : "var(--accent)");
  const showMap = $derived(!!visibleAgents.length && (picture !== "project" || (graph?.nodes.length ?? 0) > 0));
  const projectEmpty = $derived(picture === "project" && !(graph?.nodes.length));
  /** Below 640px the map sits behind the Map chip so the list and inspector get the height. */
  let mapOpen = $state(false);
</script>

{#snippet chunkState(icon: string, name: string, retry?: () => void)}
  <!-- A lazy workspace: loading, or (with retry) why it couldn't load. -->
  <div class="empty workspace-loading" role={retry ? "alert" : "status"} aria-busy={!retry}>
    <Icon name={icon} size={28} /><p>{retry ? `Couldn't load ${name}` : `Loading ${name}…`}</p>
    {#if retry}<span>Try again, or reload the app if it still won't open.</span><div class="load-actions"><Button size="sm" onclick={retry}>Try again</Button><Button size="sm" variant="ghost" onclick={() => window.location.reload()}>Reload app</Button></div>{/if}
  </div>
{/snippet}

{#snippet limits(items: string[], open: boolean)}
  <details class="limits" {open}>
    <summary><Icon name="info" size={12} />What this can and can't see</summary>
    <!-- svelte-ignore a11y_no_noninteractive_tabindex (a scrollable region must be keyboard-reachable) -->
    <div class="limits-scroll" role="region" tabindex="0" aria-label="What this can and can't see"><ul>{#each items as l}<li>{l}</li>{/each}</ul></div>
  </details>
{/snippet}

<div class="agents-root" class:reduced>
  {#if section === "capabilities"}
    {#if CapabilityWorkspace}
      <CapabilityWorkspace {report} {query} {selectedAgent} {dark} {reduced} loading={capabilitiesLoading} error={capabilitiesError} demo={flowProps.demo} {onselectagent} onopendetails={() => { section = "overview"; }} onclearquery={flowProps.onclearquery} onretry={onrefreshcapabilities} onrecordedcalls={() => { flowSource = "calls"; section = "flow"; }} {onsettings} onsecurity={() => { section = "insights"; }} />
    {:else if capabilityChunkError}
      {@render chunkState("plug", "MCP & skills", loadCapabilityWorkspace)}
    {:else}
      {@render chunkState("plug", "MCP & skills")}
    {/if}
  {:else if section === "insights"}
    {#if SecurityWorkspace}
      <SecurityWorkspace {report} {selectedAgent} {inventory} {onselectagent} {onsettings} {oninventory} />
    {:else if securityChunkError}
      {@render chunkState("shield", "Security", loadSecurityWorkspace)}
    {:else}
      {@render chunkState("shield", "Security")}
    {/if}
  {:else if section === "flow"}
    <div class="flow-body" id="agents-flow"><AgentFlowView {query} {dark} {reduced} {...flowProps} {report} {selectedAgent} {onselectagent} bind:mode={flowSource} /></div>
  {:else}
<header class="section-bar">
  <SegmentedControl label="Map picture" bind:value={picture} options={[
    { value: "context", label: "Computer", title: agentPicture && selectedInfo ? `${selectedInfo.name} and the systems it talks to` : "Context: this computer, the agents on it, and systems they talk to" },
    { value: "footprint", label: "Footprint", title: agentPicture && selectedInfo ? `${selectedInfo.name}: folders, tools, ports and hosts` : "Containers: folders, tools, ports and hosts across every agent" },
    { value: "project", label: "Project", title: projectPath ? (agentPicture && selectedInfo ? `${selectedInfo.name} in ${projectLabel}` : `Components in ${projectLabel}`) : "Select a folder on Footprint to see that source tree", disabled: !projectPath },
  ]} />
  <div class="section-actions">
    <ActionPill toggle icon="sidebar" label={rail ? "Hide cards" : "Show cards"} pressed={rail} title={rail ? "Hide agent cards so the map uses the full width" : "Show agent cards"} onclick={() => (rail = !rail)} />
    {#if picture !== "context"}<ActionPill toggle icon="history" label="Recent projects" pressed={recent} title="Show projects the agent opened recently (from its own project list), not only where it works now" onclick={() => (recent = !recent)} />{/if}
    <ActionPill toggle icon="layers" label="Legend" pressed={widgets} title="Show or hide the legend and counts" onclick={() => (widgets = !widgets)} />
  </div>
</header>
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="agents" id="agents-overview" class:rail-off={!rail} class:has-details={!!selectedInfo} class:map-open={mapOpen} {onkeydown}>
  {#if !report && capabilitiesError}
    <div class="empty" role="alert">
      <Icon name="alert" size={28} />
      <p>Couldn't look up the agents</p>
      <span>{capabilitiesError}</span>
      {#if onrefreshcapabilities}<Button size="sm" onclick={onrefreshcapabilities} loading={capabilitiesLoading} loadingText="Trying again…">Try again</Button>{/if}
    </div>
  {:else if !report}
    <div class="empty" aria-busy="true"><Icon name="bot" size={28} /><p>Looking for agents…</p></div>
  {:else if report.agents.length === 0}
    <div class="empty">
      <Icon name="bot" size={28} />
      <p>No agents or developer tools running</p>
      <span>Start Claude Code, Codex, Cursor, Copilot, Gemini CLI, Windsurf, Aider, Docker Desktop or another tool: its folders, the ports and apps it started, connections and access show up here.</span>
      {#if report.limits.length}
        {@render limits(report.limits, true)}
      {/if}
    </div>
  {:else}
    {#if rail}
    <aside class="rail" aria-label="Agents">
      <header class="rail-head">
        <h2>Agents <span class="n">{visibleAgents.length}{#if visibleAgents.length !== report.agents.length}{" / "}{report.agents.length}{/if}</span></h2>
        <span class="hint" title="↑↓ switches agents · click a folder to zoom into that project · Enter opens a map node">↑↓ to switch agents</span>
        <!-- Narrow windows: agent chips instead of cards, and the map behind a toggle. -->
        <div class="chips" role="group" aria-label="Choose an agent">
          {#each visibleAgents as a (a.id)}
            <button type="button" class="chip" aria-pressed={a.id === selectedAgent} onclick={() => pick(a.id)}><i style="background: {colorOf(a.id)}" aria-hidden="true"></i>{a.name}</button>
            <button type="button" class="chip" aria-pressed={compareIds.includes(a.id)} onclick={() => { compareIds = compareIds.includes(a.id) ? compareIds.filter((id) => id !== a.id) : [...compareIds, a.id].slice(-2); }}>Compare</button>
          {/each}
          <button type="button" class="chip map-toggle" aria-pressed={mapOpen} onclick={() => { mapOpen = !mapOpen; if (mapOpen && selectedInfo) closeDetails(); }}><Icon name="graph" size={12} />Map</button>
        </div>
        {#if fleet}
          <div class="fleet-card" aria-label="Fleet memory distribution">
            <div class="fleet-top">
              <span><b>{humanBytes(fleet.total)}</b> {fleet.fromProcessTable ? "process-table total" : `across ${fleet.count === 1 ? "1 agent" : `${fleet.count} agents`}`}</span>
              {#if fleet.share}<span class="fleet-share">{fleet.share}</span>{/if}
            </div>
            {#if fleet.breakdown.length > 1}
              <div class="fleet-bar" role="group" aria-label="Memory share by agent">
                {#each fleet.breakdown as seg (seg.id)}
                  {@const segColor = colorOf(seg.id)}
                  <button
                    type="button"
                    class="fleet-seg"
                    class:active={seg.id === selectedAgent}
                    style="flex-grow: {Math.max(1, seg.bytes)}; background: {segColor}"
                    title="{seg.name}: {humanBytes(seg.bytes)} ({Math.round(seg.pct)}%)"
                    aria-label="{seg.name}: {humanBytes(seg.bytes)}"
                    onclick={() => pick(seg.id)}
                  ></button>
                {/each}
              </div>
              <div class="fleet-legend">
                {#each fleet.breakdown.slice(0, 4) as seg (seg.id)}
                  {@const segColor = colorOf(seg.id)}
                  <button type="button" class="fleet-chip" class:active={seg.id === selectedAgent} onclick={() => pick(seg.id)}>
                    <i style="background: {segColor}" aria-hidden="true"></i>
                    <span>{seg.name}</span>
                    <b>{humanBytes(seg.bytes)}</b>
                  </button>
                {/each}
              </div>
            {:else if fleet.top}
              <button type="button" class="jump" onclick={() => pick(fleet.top!.id)}>{fleet.top.name} uses the most</button>
            {/if}
          </div>
        {/if}
      </header>
      {#if compared.length === 2}
        <section class="compare" aria-label="Compare two agents">
          {#each compared as agent (agent.id)}
            <article>
              <h3>{agent.name}</h3>
              <p>RAM {agent.memory_bytes ? humanBytes(agent.memory_bytes) : "unknown"}</p>
              <p>CPU {agent.cpu_unknown ? "unknown" : `${agent.cpu_percent.toFixed(1)}%`}</p>
              <p>Ports {agent.ports.length}</p>
              <p>MCP {agent.capabilities?.mcp_servers.length ?? "unknown"}</p>
              <p>Skills {agent.capabilities?.skills.length ?? "unknown"}</p>
            </article>
          {/each}
        </section>
      {/if}
      <div class="cards" id="agent-list">
        {#each visibleAgents as a (a.id)}
          <AgentCard agent={a} {report} color={colorOf(a.id)} maxMemory={fleet?.top?.bytes} selected={a.id === selectedAgent} onselect={() => pick(a.id)} onnavigate={(id) => pick(id)}
            onhover={(on) => (hover = on ? a.id : null)} now={report.taken_at_ms || Date.now()} />
        {:else}
          <div class="no-matches"><Icon name="search" size={20} /><p>No agents match this search</p><span>Search by name, tool, folder, port or process ID.</span></div>
        {/each}
      </div>
      {@render limits(report.limits, false)}
    </aside>
    {/if}
    <div class="map">
      {#if visibleAgents.length || projectPath}
      <div class="chrome-host">
        <div class="chrome">
          {#if widgets && stats && !projectEmpty}
            <div class="stats" aria-live="polite">
              <span class="sr-only">{pictureHint}</span>
              <span><b>{stats.agents}</b> {picture === "project" ? noun(stats.agents, "agent in this project", "agents in this project") : noun(stats.agents, "agent")}</span>
              {#if agentPicture && selectedInfo}<span><b>{humanBytes(selectedInfo.memory_bytes)}</b> RAM</span>{:else if fleet}<span><b>{humanBytes(fleet.total)}</b> RAM</span>{/if}
              {#if picture !== "context"}<span><b>{stats.folders}</b> {noun(stats.folders, "folder")}</span>{/if}
              {#if picture !== "context"}<span class="opt"><b>{stats.ports}</b> ports &amp; services</span>{/if}
              <span class="opt">{plural(stats.hosts, "remote host")}</span>
              {#if stats.omittedLinks}<span class="opt">+{stats.omittedLinks} unlisted links</span>{/if}
            </div>
          {/if}
          {#if widgets && !projectEmpty}
            <div class="legend" aria-hidden="true">
              {#each legend as [k, l, icon]}<span class="lg lg-{k}"><Icon name={icon} size={11} />{l}</span>{/each}
              <span class="lg"><svg width="22" height="6"><line x1="0" y1="3" x2="22" y2="3" stroke="currentColor" stroke-width="1.6" stroke-dasharray="4 3" /></svg>recent / remote / inferred</span>
            </div>
          {/if}
        </div>
      </div>
      {/if}
      {#if projectEmpty}
        <div class="empty">
          <Icon name="folder" size={28} />
          <p>No agents in this project match</p>
          <span>Open Footprint and click a working folder, or clear search. Only observed agents, ports, tools and hosts for that path are shown.</span>
        </div>
      {:else if showMap}
      <SvelteFlow
        bind:nodes
        bind:edges
        {nodeTypes}
        {edgeTypes}
        colorMode={dark ? "dark" : "light"}
        fitView
        fitViewOptions={{ padding: FIT_PADDING, maxZoom: 1.1, minZoom: FIT_MIN_ZOOM }}
        minZoom={0.2}
        maxZoom={2}
        nodesDraggable={false}
        nodesConnectable={false}
        elementsSelectable={true}
        proOptions={{ hideAttribution: true }}
        onnodeclick={({ node }) => activate((node.data as FootFlowNode["data"]).node)}
        onnodepointerenter={({ node }) => { if (node.type !== "header") hover = node.id; }}
        onnodepointerleave={() => (hover = null)}
        onpaneclick={() => { picked = null; if (selectedAgent) onselectagent(null); }}
      >
        <RevealNode id={selectedInfo && graph?.nodes.some((n) => n.id === selectedInfo.id) ? selectedInfo.id : null} {reduced} obstacle={() => document.getElementById("agent-details")} />
        <FitOnChange token={sig} focus={null} {reduced} open={!!selectedInfo} {near} obstacle={() => document.getElementById("agent-details")} />
        <Background gap={22} size={1.2} />
        <Controls showLock={false} orientation="horizontal" position="bottom-left" fitViewOptions={{ padding: FIT_PADDING, maxZoom: 1.1, minZoom: FIT_MIN_ZOOM, duration: reduced ? 0 : 320 }} />
        <AutoMiniMap {dark} />
      </SvelteFlow>
      {/if}
    </div>
    {#if selectedInfo}
      {@const a = selectedInfo}
      <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
      <aside class="details" id="agent-details" aria-label="Agent details" onkeydown={detailsKey}>
        {#key a.id}
          <AgentDetails bind:this={detailsView} agent={a} {report} {entries} color={colorOf(a.id)} onclose={closeDetails}
            onflow={() => { flowSource = "connections"; section = "flow"; }}
            {onentry} onreveal={(path) => onreveal(a.id, path)} oneditor={(path) => oneditor(a.id, path)}
            onfolder={(path) => { projectPath = path; openFolder(path, a.id); }}
            oncapabilities={() => { section = "capabilities"; }} oninsights={() => { section = "insights"; }} {oninventory}
            onstop={(entry) => onstop(entry, a.id)} onstopall={() => onstopall(a.id)} now={report.taken_at_ms || Date.now()} />
        {/key}
      </aside>
    {/if}
  {/if}
</div>
  {/if}
</div>

{#if folderTarget}
  <FolderActions target={folderTarget} ownerName={folderOwnerName} available={!!folderOwner} {platform} demo={flowProps.demo ?? false} {onreveal} {oneditor} onclose={() => (folderTarget = null)} />
{/if}

<style>
  /* The query container is the root: a container query never restyles the container itself. */
  .agents-root { height: 100%; min-height: 0; display: flex; flex-direction: column; background: var(--bg); container-type: inline-size; }
  .workspace-loading { flex: 1; padding: 24px; box-sizing: border-box; }
  .load-actions { display: flex; justify-content: center; flex-wrap: wrap; gap: 8px; margin-top: 12px; }
  .agents.rail-off { grid-template-columns: 1fr; }
  .agents.has-details { grid-template-columns: minmax(280px, 320px) 1fr minmax(360px, 430px); }
  .agents.rail-off.has-details { grid-template-columns: 1fr minmax(360px, 430px); }
  .details { min-width: 0; min-height: 0; overflow: auto; border-left: 1px solid var(--border); background: var(--surface); box-shadow: var(--shadow-sm); }
  .flow-body { flex: 1; min-height: 0; }
  .section-bar { display: flex; align-items: center; flex-wrap: wrap; gap: 8px 10px; min-height: 46px; padding: 8px 16px; background: var(--surface); border-bottom: 1px solid var(--border); flex: none; }
  .section-actions { display: flex; align-items: center; gap: 6px; margin-left: auto; }
  .agents { position: relative; flex: 1; min-height: 0; display: grid; grid-template-columns: minmax(300px, 340px) 1fr; background: var(--bg); }
  .rail { min-height: 0; display: flex; flex-direction: column; border-right: 1px solid var(--border); background: var(--bg); }
  .rail-head { padding: 12px 16px 8px; display: grid; gap: 8px; }
  h2 { margin: 0; display: flex; align-items: center; gap: 8px; font-size: var(--fs-heading); line-height: var(--lh-heading); letter-spacing: var(--ls-heading); font-weight: var(--fw-semibold); }
  .n { font-size: var(--fs-caption); line-height: var(--lh-caption); font-weight: var(--fw-medium); color: var(--muted); background: var(--surface-2); padding: 0 7px; border-radius: 999px; font-variant-numeric: tabular-nums; }
  .hint { font-size: var(--fs-caption); line-height: var(--lh-caption); color: var(--muted); }
  .fleet-card { display: grid; gap: 6px; padding: 8px 10px; border: 1px solid var(--border); border-radius: var(--r-md); background: var(--surface); font-size: var(--fs-caption); line-height: var(--lh-caption); color: var(--muted); }
  .fleet-top { display: flex; flex-wrap: wrap; align-items: baseline; justify-content: space-between; gap: 4px 8px; }
  .fleet-top b { color: var(--text); font-variant-numeric: tabular-nums; }
  .fleet-share { padding: 1px 7px; border-radius: var(--r-full); background: var(--surface-2); color: var(--text-2); font-weight: var(--fw-medium); font-variant-numeric: tabular-nums; }
  .fleet-bar { display: flex; gap: 2px; height: 7px; border-radius: var(--r-full); overflow: hidden; background: var(--surface-2); }
  .fleet-seg { border: 0; padding: 0; min-width: 6px; border-radius: 2px; cursor: pointer; opacity: 0.86; transition: opacity var(--dur-1) var(--ease); }
  .fleet-seg:hover, .fleet-seg.active { opacity: 1; }
  .fleet-legend { display: flex; flex-wrap: wrap; gap: 4px; }
  .fleet-chip { display: inline-flex; align-items: center; gap: 4px; padding: 1px 6px; border: 1px solid var(--border); border-radius: var(--r-full); background: var(--surface-2); color: var(--text-2); font: inherit; cursor: pointer; font-variant-numeric: tabular-nums; }
  .fleet-chip:hover, .fleet-chip.active { border-color: var(--border-strong); color: var(--text); background: var(--surface); }
  .fleet-chip i { width: 6px; height: 6px; border-radius: 50%; flex: none; }
  .fleet-chip b { color: var(--text); font-weight: var(--fw-medium); }
  .jump { border: 0; padding: 0; background: none; color: var(--accent); font: inherit; cursor: pointer; text-decoration: underline; text-underline-offset: 2px; justify-self: start; }
  .jump:focus-visible { outline: 2px solid var(--ring); outline-offset: 2px; border-radius: 3px; }
  .cards { flex: 1; min-height: 0; overflow: auto; padding: 4px 16px 16px; display: grid; grid-auto-rows: max-content; align-content: start; gap: 10px; }
  .limits { border-top: 1px solid var(--border); padding: 8px 14px 10px; font-size: var(--fs-caption); line-height: var(--lh-caption); color: var(--muted); }
  .limits summary { display: inline-flex; align-items: center; gap: 6px; min-height: 24px; cursor: pointer; color: var(--text-2); }
  .limits-scroll { max-height: 160px; overflow: auto; }
  .limits-scroll:focus-visible { outline: 2px solid var(--ring); outline-offset: 2px; }
  .limits ul { margin: 6px 0 0; padding-left: 16px; display: grid; gap: 3px; }
  .map { position: relative; min-width: 0; min-height: 0; }
  .chrome-host { position: absolute; top: 16px; left: 16px; z-index: 5; pointer-events: none; }
  .chrome-host .bar, .chrome-host .stats, .chrome-host .legend { pointer-events: auto; }
  .map :global(.svelte-flow) { --xy-background-color: var(--bg); --xy-controls-button-background-color: var(--surface); --xy-controls-button-color: var(--text-2); --xy-controls-button-border-color: var(--border); --xy-minimap-background-color: var(--surface); }
  .map :global(.svelte-flow__node-agent), .map :global(.svelte-flow__node-foot), .map :global(.svelte-flow__node-header) { padding: 0; border: 0; background: transparent; box-shadow: none; width: auto; border-radius: 14px; }
  .map :global(.svelte-flow__node:focus-visible) { outline: 2px solid var(--accent); outline-offset: 3px; }
  .map :global(.svelte-flow__node-header) { pointer-events: none; }
  .map :global(.svelte-flow__controls) { box-shadow: var(--shadow-sm); border-radius: 10px; overflow: hidden; border: 1px solid var(--border); }
  .map :global(.svelte-flow__minimap) { border-radius: 12px; overflow: hidden; border: 1px solid var(--border); box-shadow: var(--shadow-sm); opacity: 0.72; }
  .map :global(.svelte-flow__background) { --xy-background-pattern-color: var(--border); }
  .chrome { display: flex; flex-direction: column; align-items: flex-start; gap: 5px; max-width: min(100%, 560px); }
  /* Floating map chrome: frosted, hairline, compact, so the graph keeps the room. */
  .bar, .stats, .legend { background: var(--overlay); border: 1px solid var(--border); box-shadow: var(--shadow-sm); -webkit-backdrop-filter: blur(8px); backdrop-filter: blur(8px); }
  .bar { display: flex; gap: 4px; align-items: center; width: max-content; padding: 3px; border-radius: var(--r-full); }
  .stats { display: flex; gap: 4px 12px; width: max-content; padding: 4px 10px; border-radius: var(--r-full); font-size: var(--fs-caption); line-height: var(--lh-caption); color: var(--muted); font-variant-numeric: tabular-nums; }
  .stats b { color: var(--text); font-weight: var(--fw-semibold); }
  .legend { display: flex; flex-wrap: wrap; gap: 2px 10px; max-width: 520px; padding: 4px 10px; border-radius: var(--r-lg); font-size: var(--fs-caption); line-height: var(--lh-caption); color: var(--muted); }
  .lg { display: inline-flex; align-items: center; gap: 4px; }
  .lg-agent { color: var(--agent-1); }
  .lg-machine { color: var(--tone-blue); }
  .lg-folder :global(svg) { color: var(--tone-amber); }
  .lg-port :global(svg) { color: var(--tone-green); }
  .lg-service :global(svg) { color: var(--tone-violet); }
  .lg-tool :global(svg) { color: var(--tone-violet); }
  .lg-remote :global(svg) { color: var(--tone-blue); }
  .empty { grid-column: 1 / -1; height: 100%; display: grid; place-content: center; justify-items: center; gap: 6px; color: var(--muted); text-align: center; }
  .empty p { margin: 6px 0 0; color: var(--text); font-weight: var(--fw-semibold); }
  .empty span { font-size: var(--fs-body); line-height: var(--lh-body); max-width: 380px; }
  .empty :global(.ui-btn) { margin-top: 8px; }
  .empty .limits { margin-top: 12px; max-width: 460px; text-align: left; }
  .no-matches { padding: 20px 4px; display: grid; gap: 6px; justify-items: center; text-align: center; color: var(--muted); }
  .no-matches p { margin: 0; font-size: var(--fs-body); line-height: var(--lh-body); color: var(--text); }
  .no-matches span { font-size: var(--fs-caption); line-height: var(--lh-caption); }
  @container (max-width: 1100px) { .stats .opt { display: none; } }
  @container (max-width: 1100px) {
    .agents.has-details { grid-template-columns: minmax(260px, 300px) 1fr; }
    .agents.rail-off.has-details { grid-template-columns: 1fr; }
    .details { position: absolute; top: 8px; right: 8px; bottom: 8px; width: min(400px, calc(100% - 16px)); z-index: 6; border: 1px solid var(--border); border-radius: 14px; box-shadow: var(--shadow-md); }
  }
  @container (max-width: 860px) {
    .agents:not(.rail-off) { grid-template-columns: 1fr; grid-template-rows: minmax(0, 52%) 1fr; }
    .rail { border-right: 0; border-bottom: 1px solid var(--border); }
    .stats, .legend { display: none; }
    /* A narrow window gets a bottom sheet instead of a side panel; the map pans clear of it. */
    .details { top: auto; left: 8px; right: 8px; width: auto; height: min(52%, 420px); }
    /* With the agent list showing, list and details stack and take turns with the map, so
       nothing sits on top of a node. Closing the details brings the map back. */
    .agents.has-details:not(.rail-off) { grid-template-rows: minmax(0, 40%) 1fr; }
    .agents.has-details:not(.rail-off) .map { display: none; }
    .agents.has-details:not(.rail-off) .details { position: static; width: auto; height: auto; border: 0; border-top: 1px solid var(--border); border-radius: 0; box-shadow: none; }
  }
  .chips { display: none; }
  @container (max-width: 640px) {
    .section-bar { min-height: 0; padding: 4px 12px; gap: 4px 8px; }
    .section-actions :global(.action-pill) { height: var(--h-xs); padding: 0 9px; }
    /* One line of fleet memory, agent chips, then the inspector (or the map) at full height. */
    .agents, .agents:not(.rail-off), .agents.has-details:not(.rail-off) { grid-template-columns: 1fr; grid-template-rows: auto minmax(0, 1fr); }
    .rail { border-bottom: 1px solid var(--border); }
    .rail-head { padding: 8px 10px 6px; gap: 6px; }
    .hint, .fleet-bar, .fleet-legend, .jump, .rail > .limits { display: none; }
    /* Nothing selected and the map closed: the cards fill the screen. */
    .agents:not(.has-details):not(.map-open) { grid-template-rows: minmax(0, 1fr); }
    .agents.has-details .cards, .agents.map-open .cards { display: none; }
    .fleet-card { padding: 4px 8px; }
    .chips { display: flex; gap: 6px; overflow-x: auto; scrollbar-width: none; padding-bottom: 2px; }
    .chip { flex: none; display: inline-flex; align-items: center; gap: 5px; min-height: 28px; padding: 2px 10px; border: 1px solid var(--border); border-radius: var(--r-full); background: var(--surface); color: var(--text-2); font: inherit; font-size: var(--fs-caption); line-height: var(--lh-caption); cursor: pointer; white-space: nowrap; }
    .chip[aria-pressed="true"] { border-color: var(--accent); background: var(--accent-softer, var(--surface-2)); color: var(--text); }
    .chip:focus-visible { outline: 2px solid var(--ring); outline-offset: 1px; }
    .chip i { width: 7px; height: 7px; border-radius: 50%; }
    .agents:not(.map-open):not(.rail-off) .map, .agents.has-details:not(.rail-off) .map { display: none; }
    /* "Hide cards" still gives the map the whole screen. */
    .agents.rail-off { grid-template-rows: minmax(0, 1fr); }
    .agents.rail-off.has-details .map { display: none; }
    .agents.has-details .details, .agents.has-details:not(.rail-off) .details { position: static; width: auto; height: auto; border: 0; border-radius: 0; box-shadow: none; }
  }
  .reduced :global(*) { animation: none !important; transition: none !important; }
</style>
