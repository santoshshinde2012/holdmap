<script lang="ts">
  // "Scan with…" for one skill or MCP server: the analyzers that can look at it, their state, and
  // a run button for the ones you already approved. Turning one on stays in Settings, behind its
  // permissions sheet, so consent and sandboxing are unchanged; nothing here runs by itself.
  import Button from "../ui/Button.svelte";
  import { insightsStore } from "../../lib/insights-store.svelte";
  import { securityRuns } from "../../lib/security-runs.svelte";
  import { stepLabel } from "../../lib/security-view";
  import { installDialog } from "../../lib/install-dialog.svelte";
  import { findingsStanding, scannersFor, STATE_LABEL } from "../../lib/analyzers";
  import { trustStore } from "../../lib/trust-store.svelte";
  import { trustStanding } from "../../lib/trust";

  let { kind, subject, folder = null, onsettings, onsecurity }: {
    kind: "skill" | "mcp";
    /** The skill's id, to show its own findings (MCP findings are about the packages it launches). */
    subject: string | null;
    /** Skill folder, so findings still match when another agent holds the same file. */
    folder?: string | null;
    onsettings?: () => void;
    onsecurity?: () => void;
  } = $props();
  const scanners = $derived(scannersFor(insightsStore.analyzers, kind));
  const findings = $derived(findingsStanding(insightsStore.insights, subject, folder));
  const trustText = $derived.by(() => {
    if (kind !== "skill" || !subject) return "";
    return trustStanding(trustStore.report, trustStore.busy, subject, folder);
  });
  $effect(() => { if (kind === "skill" && !trustStore.report && !trustStore.busy) void trustStore.load(); });
  let busy = $state<string | null>(null);
  let note = $state<string | null>(null);

  async function scan(id: string, name: string) {
    if (busy) return;
    busy = id; note = null;
    try {
      const a = insightsStore.analyzers.find((x) => x.id === id);
      if (!a) return;
      await securityRuns.start([a]); // the run dock shows progress and refreshes findings
      const s = securityRuns.stepFor(id);
      note = `${name}: ${s?.phase === "done" ? (s.subjects === 0 ? stepLabel(s) : "done") : s?.note ?? s?.phase ?? "done"}`;
    } catch (e) { note = `${name} failed: ${String(e)}`; }
    finally { busy = null; }
  }
</script>

<section class="scan" class:skill={kind === "skill"} aria-label="Scan with analyzers">
  {#if kind === "skill"}
    <h4>Security</h4>
    <dl>
      <div><dt>Trust</dt><dd>{trustText}</dd></div>
      <div><dt>Findings</dt><dd>{findings}{#if onsecurity && findings !== "Not scanned"}{" "}<button type="button" class="link" onclick={onsecurity}>Open Security</button>{/if}</dd></div>
    </dl>
  {/if}
  <h4>Scan with…</h4>
  {#if !scanners.length}
    <p class="muted">No analyzer for {kind === "skill" ? "skills" : "MCP packages"} yet.{#if onsettings} <button type="button" class="link" onclick={onsettings}>Add one</button>{/if}</p>
  {:else}
    <ul>
      {#each scanners as a (a.id)}
        <li>
          <span class="name">{a.name}<small>{STATE_LABEL[a.state]}</small></span>
          {#if a.state === "approved"}
            <Button size="xs" icon="shield" disabled={!!busy} onclick={() => scan(a.id, a.name)}>{busy === a.id ? "Scanning…" : "Scan"}</Button>
          {:else if onsettings}
            {#if a.state === "not_installed"}<Button size="xs" variant="ghost" icon="download" onclick={() => installDialog.show(a.id)}>Install…</Button>{:else}<Button size="xs" variant="ghost" onclick={onsettings}>Review…</Button>{/if}
          {/if}
        </li>
      {/each}
    </ul>
    <p class="muted">Off until you approve it. Scans run sandboxed over every {kind === "skill" ? "skill" : "pinned package"} it covers.</p>
  {/if}
  {#if note}<p class="muted" role="status">{note}</p>{/if}
</section>

<style>
  .scan { display: grid; gap: 8px; max-width: 760px; margin-top: 16px; padding: 12px; border: 1px solid var(--border); border-radius: 12px; background: var(--surface-2); }
  .skill { border: 0; background: color-mix(in srgb, var(--k, var(--tone-amber)) 8%, var(--surface-2)); }
  .skill dl + h4 { margin-top: 2px; padding-top: 10px; border-top: 1px solid color-mix(in srgb, var(--k, var(--tone-amber)) 16%, var(--border)); }
  h4, p { margin: 0; }
  h4 { font-size: var(--fs-caption); line-height: var(--lh-caption); letter-spacing: var(--ls-label); text-transform: uppercase; color: var(--muted); font-weight: var(--fw-semibold); }
  dl { display: grid; gap: 8px; margin: 0; }
  dl div { display: grid; grid-template-columns: 88px minmax(0, 1fr); gap: 8px; }
  dt { margin: 0; color: var(--muted); font-size: var(--fs-caption); line-height: var(--lh-caption); }
  dd { margin: 0; color: var(--text); font-size: var(--fs-body-sm); line-height: var(--lh-body-sm); }
  ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 6px; }
  li { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
  .name { display: grid; font-size: var(--fs-body-sm); line-height: var(--lh-body-sm); color: var(--text-2); }
  .name small, .muted { color: var(--muted); font-size: var(--fs-caption); line-height: var(--lh-caption); }
  .link { border: 0; background: none; padding: 0; color: var(--accent); font: inherit; font-size: inherit; cursor: pointer; text-decoration: underline; }
</style>
