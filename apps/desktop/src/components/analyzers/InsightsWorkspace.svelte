<script lang="ts">
  // Names for agents that aren't running or weren't scanned; live data wins.
  const KNOWN_AGENT_NAMES: Record<string, string> = { "claude-code": "Claude Code", codex: "Codex", cursor: "Cursor", windsurf: "Windsurf" };
  // The Security tab: a summary header, findings (grouped, filterable, expandable inline), the
  // analyzer gallery, and the pipeline graphs. Shaping lives in lib/security-view.ts; runs in
  // lib/security-runs.svelte.ts. Analyzers stay off until approved in their permissions sheet.
  import { untrack } from "svelte";
  import Icon from "../Icon.svelte";
  import ActionPill from "../ui/ActionPill.svelte";
  import Button from "../ui/Button.svelte";
  import IconButton from "../ui/IconButton.svelte";
  import SegmentedControl from "../ui/SegmentedControl.svelte";
  import AnalyzerGallery from "./AnalyzerGallery.svelte";
  import SecuritySummary from "../security/SecuritySummary.svelte";
  import ExportActions from "../ui/ExportActions.svelte";
  import { reportFilename, securityCsv, securityMarkdown, securityReport, securitySarif, securitySummaryText } from "../../lib/report-export";
  import SkillExplainer from "../security/SkillExplainer.svelte";
  import PipelineSubjects from "../security/PipelineSubjects.svelte";
  import RunHistory from "../security/RunHistory.svelte";
  import { securityTab, type SecurityTab } from "../../lib/security-tab.svelte";
  import FindingsPanel from "../security/FindingsPanel.svelte";
  // Risks and Skills load with their tabs so the Security workspace stays small.
  const loadRiskPanel = () => import("../security/RiskPanel.svelte");
  const loadSkillTrustPanel = () => import("../security/SkillTrustPanel.svelte");
  import { trustStore } from "../../lib/trust-store.svelte";
  import { scheduler } from "../../lib/schedule-driver.svelte";
  import { untilLabel } from "../../lib/schedule";
  import { loadAnalyzerGraphs, type AnalyzerGraphs } from "./graph/load-graphs";
  import { insightsStore } from "../../lib/insights-store.svelte";
  import { securityRuns } from "../../lib/security-runs.svelte";
  import { inventories } from "../../lib/agent-config";
  import { applyFilter, emptyFilter, findingItems, securitySummary, type FindingFilter } from "../../lib/security-view";
  import type { Severity } from "../../lib/analyzers";
  import type { AgentsReport } from "../../lib/types";

  let { report, selectedAgent = null, inventory = false, onselectagent, onsettings, oninventory }: {
    report: AgentsReport | null;
    /** The app's selected running agent; picking it in the agent filter keeps the app in step. */
    selectedAgent?: string | null;
    /** Whether the opt-in inventory is on (needed for skills and agents that aren't running). */
    inventory?: boolean;
    onselectagent?: (id: string | null) => void;
    onsettings?: () => void;
    oninventory?: () => void;
  } = $props();

  const inv = $derived(inventories(report));
  const agents = $derived([...new Map(inv.map((i) => [i.product, { product: i.product, name: i.name, id: i.id }])).values()]);
  const skillsTotal = $derived(new Set(inv.flatMap((i) => i.capabilities?.skills.map((s) => s.id) ?? [])).size);
  const summary = $derived(securitySummary(insightsStore.insights, insightsStore.analyzers, agents, skillsTotal));
  const allItems = $derived(findingItems(insightsStore.insights, insightsStore.analyzers, new Map(agents.map((a) => [a.product, a.name]))));
  const approved = $derived(insightsStore.analyzers.filter((a) => a.state === "approved"));

  if (!securityTab.value) securityTab.value = insightsStore.analyzers.some((a) => a.state === "approved") ? "findings" : "analyzers";
  const tab = $derived<SecurityTab>(securityTab.value === "results" ? "findings" : securityTab.value === "graph" ? "analyzers" : securityTab.value ?? "findings");
  const setTab = (t: SecurityTab) => (securityTab.value = t);
  let findingsTable = $state(false);
  $effect(() => { if (securityTab.value === "results") findingsTable = true; });
  const pipeline = $derived(securityTab.pipeline);
  // Opening Security from an agent (its card's "Open Security") scopes the findings to it.
  const fromApp = $derived(report?.agents.find((a) => a.id === selectedAgent)?.product ?? null);
  let filter = $state<FindingFilter>({ ...emptyFilter(), agent: untrack(() => fromApp) });
  /** What an export carries: exactly what the filter shows on screen. */
  const exportable = $derived(applyFilter(allItems, filter));
  const included = $derived(inclusion(filter));
  function inclusion(f: FindingFilter): string {
    const parts = [f.showClosed ? "open and reviewed findings" : "open findings"];
    if (f.severities.length) parts.push(`severity ${f.severities.join("/")}`);
    if (f.agent) parts.push(`agent ${agents.find((a) => a.product === f.agent)?.name ?? f.agent}`);
    if (f.query) parts.push(`matching "${f.query}"`);
    return `Only what's on screen: ${parts.join(", ")}`;
  }
  let lastAgent: string | null = untrack(() => fromApp);
  $effect(() => {
    const a = filter.agent;
    if (a === lastAgent) return;
    lastAgent = a;
    const id = agents.find((x) => x.product === a)?.id;
    if (id && id !== selectedAgent) onselectagent?.(id);
  });

  let graphs = $state<AnalyzerGraphs | null>(null);
  let graphError = $state(false);
  $effect(() => {
    if (tab !== "analyzers" || graphs) return;
    graphError = false;
    loadAnalyzerGraphs().then((g) => (graphs = g), (e) => { console.error("Couldn't load the analyzer graphs", e); graphError = true; });
  });
  const pipelineView = $derived(insightsStore.analyzers.find((a) => a.id === pipeline) ?? null);

  function toggleSeverity(s: Severity) {
    const has = filter.severities.includes(s);
    filter = { ...filter, severities: has ? filter.severities.filter((x) => x !== s) : [...filter.severities, s] };
    if (tab !== "results") setTab("findings");
  }
  $effect(() => { if (!trustStore.report) void trustStore.load(); });
  /** Product id → display name, from every agent holdmap knows about. */
  const agentNames = $derived(new Map([...Object.entries(KNOWN_AGENT_NAMES), ...(report?.agents ?? []).map((a) => [a.product, a.name] as const), ...agents.map((a) => [a.product, a.name] as const)]));
  const trustAlerts = $derived(trustStore.alerting.length);
  const nextScan = $derived(scheduler.driver?.enabled ? scheduler.driver.nextMs : null);
  function showPipeline(id: string) { securityTab.pipeline = id; setTab("analyzers"); }
</script>

<section id="agent-insights" class="ws" aria-label="Security workspace">
  <header class="head">
    <div class="tabs"><SegmentedControl bind:value={() => tab, setTab} label="Security view" options={[{ value: "findings", label: "Findings", count: summary.open || null, countLabel: `${summary.open} open` }, { value: "risks", label: "Risks" }, { value: "skills", label: "Skills", count: trustAlerts || null, countLabel: `${trustAlerts} need a look` }, { value: "analyzers", label: "Analyzers" }]} /></div>
    {#if tab === "findings"}<div class="tools"><ActionPill toggle label="Table" pressed={findingsTable} onclick={() => (findingsTable = !findingsTable)} /></div>{/if}
    <div class="tools">
      <ActionPill icon="refresh" label="Rescan" disabled={!approved.length || securityRuns.busy} title={approved.length ? undefined : "Turn on an analyzer first"} onclick={() => securityRuns.start(approved)} />
      {#if nextScan}<span class="next" title="Scheduled scans run only while holdmap is open">Next scan {untilLabel(nextScan, Date.now())}</span>{/if}
      {#if onsettings}<IconButton icon="sliders" label="Analyzer settings" size="sm" onclick={onsettings} />{/if}
    </div>
    {#if tab === "findings" || tab === "results"}
      <div class="exports">
        <ExportActions label="Export findings" disabled={!insightsStore.insights} copy={() => securitySummaryText(exportable, summary, Date.now())}
          files={[
            { label: "Download JSON", filename: reportFilename("security", Date.now(), "json"), build: () => securityReport(exportable, summary, Date.now(), included) },
            { label: "Download SARIF 2.1.0", filename: reportFilename("security", Date.now(), "sarif"), build: () => securitySarif(exportable, undefined, included) },
            { label: "Download CSV", filename: reportFilename("security", Date.now(), "csv"), build: () => securityCsv(exportable) },
            { label: "Download Markdown", filename: reportFilename("security", Date.now(), "md"), build: () => securityMarkdown(exportable, summary, Date.now(), included) },
          ]} />
      </div>
    {/if}
  </header>
  <div class="body">

  <SecuritySummary {summary} active={filter.severities} ontoggle={toggleSeverity} />

  {#if !inventory || (trustAlerts && tab !== "skills")}
    <div class="status">
      {#if !inventory}
        <p class="note"><Icon name="info" size={12} />Stopped agents aren't scanned.{#if oninventory}<button type="button" class="link" onclick={oninventory}>Turn on inventory</button>{/if}</p>
      {/if}
      {#if trustAlerts && tab !== "skills"}
        <p class="note alert" role="status"><Icon name="alert" size={12} />{trustAlerts} skill{trustAlerts === 1 ? "" : "s"} changed or not trusted yet.<button type="button" class="link" onclick={() => setTab("skills")}>Review skills</button></p>
      {/if}
    </div>
  {/if}

  {#if tab === "analyzers"}
    <AnalyzerGallery {onsettings} onpipeline={showPipeline} />
    <div class="graphs">
      {#if !graphs}
        <p class="sub" role="status">{graphError ? "Couldn't load the graphs. Reopen this tab to try again." : "Loading…"}</p>
      {:else if pipelineView}
        <div class="ghead"><h3>{pipelineView.name}</h3><Button size="sm" variant="ghost" icon="arrow-left" onclick={() => (securityTab.pipeline = null)}>All analyzers</Button></div>
        <div class="frame"><graphs.AnalyzerPipeline view={pipelineView} height={420} /></div>
        <PipelineSubjects analyzer={pipelineView.id} items={allItems} />
      {:else}
        <div class="ghead"><h3>Coverage</h3><span class="sub">Select an analyzer to see its pipeline</span></div>
        <div class="frame"><graphs.AnalyzerOverview {report} height={440} onpipeline={(id) => (securityTab.pipeline = id)} /></div>
      {/if}
    </div>
  {:else if tab === "risks"}
    {#await loadRiskPanel()}<p class="sub" role="status">Loading…</p>{:then { default: RiskPanel }}<RiskPanel {agentNames} />{:catch}<p class="sub" role="alert">Couldn't load top risks. Reopen this tab to try again.</p>{/await}
  {:else if tab === "skills"}
    {#await loadSkillTrustPanel()}<p class="sub" role="status">Loading…</p>{:then { default: SkillTrustPanel }}<SkillTrustPanel {agentNames} skills={inv.flatMap((item) => item.capabilities?.skills ?? [])} />{:catch}<p class="sub" role="alert">Couldn't load skill trust. Reopen this tab to try again.</p>{/await}
  {:else}
    {#if filter.agent && summary.open > exportable.length}
      <p class="scope" role="status" data-findings-scope>Scoped to <b>{agentNames.get(filter.agent) ?? filter.agent}</b> · {exportable.length} of {summary.open} open<button type="button" class="link" onclick={() => (filter = { ...filter, agent: null })}>Show all</button></p>
    {/if}
    {#if findingsTable}<p class="note" data-export-scope><Icon name="info" size={12} />Exports carry {included.replace("Only what's on screen: ", "only what's on screen — ")} ({exportable.length}).</p>{/if}
    <FindingsPanel {agents} bind:filter view={findingsTable ? "table" : "list"} onsetup={() => setTab("analyzers")} />
    {#if findingsTable}<RunHistory analyzers={insightsStore.analyzers} version={securityRuns.finishedAt ?? 0} />{/if}
  {/if}
  <SkillExplainer />
  </div>
</section>


<style>
  .ws { --scroll-pad-bottom: 20px; display: flex; flex-direction: column; height: 100%; min-height: 0; background: var(--bg); }
  .head { display: flex; align-items: center; flex-wrap: wrap; gap: 8px 10px; width: 100%; min-width: 0; min-height: 46px; padding: 8px 16px; background: var(--surface); border-bottom: 1px solid var(--border); flex: none; box-sizing: border-box; }
  .body { flex: 1; min-height: 0; overflow: auto; display: grid; grid-template-columns: minmax(0, 1fr); grid-auto-rows: max-content; align-content: start; gap: 16px; padding: 20px 16px 24px; box-sizing: border-box; width: 100%; min-width: 0; }
  .body > :global(*) { min-width: 0; max-width: 100%; }
  .tools { display: flex; align-items: center; gap: 6px; margin-left: auto; min-width: 0; }
  .exports { flex: 1 1 100%; display: flex; justify-content: flex-end; width: 100%; max-width: 100%; min-width: 0; }
  .exports :global(.export) { width: 100%; max-width: 100%; justify-content: flex-end; }
  /* Six views don't fit a phone width: the tab strip scrolls sideways instead of overflowing. */
  .tabs { max-width: 100%; min-width: 0; overflow-x: auto; scrollbar-width: none; }
  .tabs::-webkit-scrollbar { display: none; }
  .next { color: var(--muted); font-size: var(--fs-caption); white-space: nowrap; }
  .status { display: grid; gap: 8px; }
  .note.alert { color: var(--text); }
  .note { display: flex; align-items: center; gap: 6px; margin: 0; color: var(--muted); font-size: var(--fs-caption); }
  .scope { justify-self: start; display: flex; align-items: center; gap: 6px; margin: 0; padding: 3px 4px 3px 10px; border: 1px solid color-mix(in srgb, var(--accent) 35%, var(--border)); border-radius: var(--r-full); background: var(--accent-softer); color: var(--text-2); font-size: var(--fs-caption); line-height: var(--lh-caption); }
  .scope b { color: var(--text); font-weight: var(--fw-semibold); }
  .scope .link { padding: 0 8px; border-radius: var(--r-full); background: var(--surface); text-decoration: none; font-weight: var(--fw-medium); }
  .link { border: 0; background: none; padding: 0 2px; min-height: 24px; color: var(--accent); font: inherit; cursor: pointer; text-decoration: underline; text-underline-offset: 2px; }
  .graphs { display: grid; align-content: start; gap: 10px; min-width: 0; }
  .ghead { display: flex; align-items: baseline; gap: 10px; }
  .ghead :global(.ui-btn) { margin-left: auto; }
  h3 { margin: 0; font-size: var(--fs-body-sm); font-weight: var(--fw-semibold); }
  .sub { margin: 0; color: var(--muted); font-size: var(--fs-caption); }
  .frame { border: 1px solid var(--border); border-radius: var(--r-lg); background: var(--bg); overflow: hidden; }
  .frame :global(.canvas) { border: 0; border-radius: 0; }
</style>
