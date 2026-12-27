<script lang="ts">
  // Compact "Needs you": grouped by rule, with local snooze. High items stay visible and say snoozed.
  import Icon from "../Icon.svelte";
  import { tooltip } from "../../lib/tooltip";
  import type { AttentionItem } from "../../lib/home";
  import { snooze, snoozed, unsnooze } from "../../lib/needs-snooze";

  let { items, lit = null, onopen, onstop, onhover }: {
    items: AttentionItem[];
    lit?: Set<string> | null;
    onopen: (item: AttentionItem) => void;
    onstop: (item: AttentionItem) => void;
    onhover: (item: AttentionItem | null) => void;
  } = $props();
  let open = $state<Record<string, boolean>>({});
  let tick = $state(0);
  const groups = $derived.by(() => {
    void tick;
    const map = new Map<string, AttentionItem[]>();
    for (const item of items) {
      const list = map.get(item.rule) ?? [];
      list.push(item);
      map.set(item.rule, list);
    }
    return [...map.entries()];
  });
  const RULE: Record<string, string> = {
    exposed: "Exposed", root: "Root", elevated: "Wider access", settings: "Settings", unpinned: "Unpinned MCP",
    "exposed-port": "Exposed ports", leftover: "Leftover servers", "rising-ram": "Rising RAM", "trust-changed": "Changed trust", analyzer: "Findings",
    "worktree-collision": "Worktree ports", "leftover-worktree": "Leftover worktrees", "orphan-child": "Orphaned tools", "supply-chain": "Supply chain", "remote-mcp": "Remote MCP",
    "repo-posture": "Repo posture", "ai-exposure": "AI exposure", "mcp-launch": "MCP launch",
  };
  function hide(item: AttentionItem, until: "hour" | "restart") {
    snooze(item.id, until === "hour" ? Date.now() : "restart");
    tick += 1;
  }
</script>

<div class="needs">
  {#each groups as [rule, rows] (rule)}
    <section aria-label="{RULE[rule] ?? rule}">
      <h3>{RULE[rule] ?? rule} <span>{rows.length}</span></h3>
      <ul>
        {#each rows as item (item.id)}
          {@const expanded = !!open[item.id]}
          {@const held = snoozed(item.id)}
          {#if !held || item.severity === "high"}
          <li class="sev-{item.severity}" class:open={expanded} class:dim={lit !== null && !lit.has(item.id)} class:snoozed={held} onmouseenter={() => onhover(item)} onmouseleave={() => onhover(null)}>
            <button type="button" class="title" aria-expanded={expanded} aria-controls="need-{item.id}"
              onclick={() => (open = { ...open, [item.id]: !expanded })} onfocus={() => onhover(item)} onblur={() => onhover(null)}>
              <span class="chev" aria-hidden="true"><Icon name="chevron-down" size={14} /></span>
              <span class="dot" aria-hidden="true"></span><span class="t">{item.title}{#if held}&nbsp;· snoozed{/if}</span>
            </button>
            <span class="acts">
              {#if item.stop}<button type="button" class="act" onclick={() => onstop(item)} aria-label="Stop… Review stop plan: {item.title}"><Icon name="stop" size={11} />Stop…</button>{/if}
              {#if held}
                <button type="button" class="act" onclick={() => { unsnooze(item.id); tick += 1; }}>Unsnooze</button>
              {:else}
                <button type="button" class="act" onclick={() => hide(item, "hour")} aria-label="1h: Snooze {item.title} for 1 hour">1h</button>
                <button type="button" class="act" onclick={() => hide(item, "restart")} aria-label="Later: Snooze {item.title} until restart">Later</button>
              {/if}
              <button type="button" class="act icon" onclick={() => onopen(item)} aria-label="Open: {item.title}" use:tooltip={{ text: "Open details", placement: "bottom" }}><Icon name="arrow" size={12} /></button>
            </span>
            {#if expanded}<p class="detail" id="need-{item.id}">{item.detail}</p>{/if}
          </li>
          {/if}
        {/each}
      </ul>
    </section>
  {/each}
</div>

<style>
  .needs { display: grid; }
  h3 { margin: 0; padding: 8px var(--sp-3) 4px; font-size: var(--fs-caption); line-height: var(--lh-caption); font-weight: var(--fw-semibold); color: var(--muted); display: flex; justify-content: space-between; }
  ul { list-style: none; margin: 0; padding: 0; display: grid; }
  li { display: grid; grid-template-columns: minmax(0, 1fr); align-items: start; gap: 4px; padding: 7px var(--sp-3); border-bottom: 1px solid var(--border); }
  li:last-child { border-bottom: 0; }
  li { transition: opacity 160ms ease; }
  li.dim { opacity: 0.9; }
  li.snoozed { opacity: 0.75; }
  li:hover, li:focus-within, li.open { background: var(--row-hover); }
  .title { min-height: 24px; display: grid; grid-template-columns: 14px 8px minmax(0, 1fr); gap: var(--sp-2); align-items: start; border: 0; background: none; padding: 0; font: inherit; color: var(--text); text-align: left; cursor: pointer; }
  .chev { display: inline-flex; margin-top: 2px; color: var(--muted); transition: transform 160ms ease; }
  .title[aria-expanded="false"] .chev { transform: rotate(-90deg); }
  @media (prefers-reduced-motion: reduce) { .chev { transition: none; } }
  .dot { width: 7px; height: 7px; margin-top: 5px; border-radius: 50%; background: var(--warn); }
  .sev-high .dot { background: var(--danger); box-shadow: 0 0 0 3px var(--danger-soft); }
  .t { font-size: var(--fs-body-sm); line-height: var(--lh-body-sm); font-weight: var(--fw-medium); overflow-wrap: break-word; }
  .acts { display: flex; gap: 4px; flex-wrap: wrap; justify-content: flex-start; padding-left: 22px; }
  .act { display: inline-flex; align-items: center; gap: 4px; height: 24px; padding: 0 8px; border: 1px solid var(--border); border-radius: var(--r-md); background: var(--surface); color: var(--text-2); font: inherit; font-size: var(--fs-caption); cursor: pointer; white-space: nowrap; }
  .act.icon { width: 24px; padding: 0; justify-content: center; }
  .act:hover { color: var(--text); border-color: var(--border-strong); }
  button:focus-visible { outline: 2px solid var(--ring); outline-offset: 1px; border-radius: var(--r-sm); }
  .detail { grid-column: 1 / -1; margin: 2px 0 2px 22px; color: var(--text-2); font-size: var(--fs-caption); line-height: var(--lh-caption); overflow-wrap: anywhere; }
</style>
