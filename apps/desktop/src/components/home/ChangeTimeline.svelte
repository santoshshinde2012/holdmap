<script lang="ts">
  // Recent port, agent and skill changes, with times, day groups and a kind filter.
  import { changeKind, dayGroup, relativeTime, type ChangeEvent, type ChangeKind } from "../../lib/changes";
  let { events = [], onopenentry, onopenagent }: { events?: ChangeEvent[]; onopenentry?: (id: string) => void; onopenagent?: (id: string) => void } = $props();
  let kind = $state<ChangeKind | "all">("all");
  const shown = $derived(events.filter((e) => kind === "all" || changeKind(e) === kind));
  const groups = $derived.by(() => {
    const today = shown.filter((e) => dayGroup(e.at) === "Today");
    const earlier = shown.filter((e) => dayGroup(e.at) === "Earlier");
    return [["Today", today], ["Earlier", earlier]] as const;
  });
  const icon = (e: ChangeEvent) => changeKind(e) === "agent" ? "agent" : changeKind(e) === "skill" ? "skill" : "port";
</script>

{#if events.length}
  <section class="wrap" aria-label="What changed">
    <header>
      <h2>What changed</h2>
      <div class="filters" role="group" aria-label="Filter changes">
        {#each [["all", "All"], ["port", "Ports"], ["agent", "Agents"], ["skill", "Skills"]] as [id, label]}
          <button type="button" class:on={kind === id} aria-pressed={kind === id} onclick={() => (kind = id as typeof kind)}>{label}</button>
        {/each}
      </div>
    </header>
    {#each groups as [label, rows]}
      {#if rows.length}
        <h3>{label}</h3>
        <ol class="timeline">
          {#each rows as item (item.at + item.text)}
            <li>
              <span class="kind" aria-hidden="true">{icon(item)}</span>
              {#if item.entryId && onopenentry}
                <button type="button" onclick={() => onopenentry(item.entryId!)}>{item.text}</button>
              {:else if item.agentId && onopenagent}
                <button type="button" onclick={() => onopenagent(item.agentId!)}>{item.text}</button>
              {:else}
                <span>{item.text}</span>
              {/if}
              <time datetime={new Date(item.at).toISOString()}>{relativeTime(item.at)}</time>
            </li>
          {/each}
        </ol>
      {/if}
    {/each}
  </section>
{/if}

<style>
  .wrap { display: grid; gap: 8px; }
  header { display: flex; justify-content: space-between; gap: 8px; align-items: center; flex-wrap: wrap; }
  h2, h3 { margin: 0; font-size: var(--fs-caption); line-height: var(--lh-caption); font-weight: var(--fw-semibold); letter-spacing: var(--ls-label); text-transform: uppercase; color: var(--muted); }
  .filters { display: flex; gap: 4px; }
  .filters button { border: 1px solid var(--border); background: var(--surface); color: var(--text-2); font: inherit; font-size: var(--fs-caption); border-radius: var(--r-md); padding: 2px 8px; cursor: pointer; }
  .filters button.on { color: var(--text); border-color: var(--border-strong); }
  .timeline { list-style: none; margin: 0; padding: 0; display: grid; gap: 6px; }
  li { display: grid; grid-template-columns: auto minmax(0, 1fr) auto; gap: 8px; align-items: baseline; font-size: var(--fs-caption); line-height: var(--lh-caption); color: var(--text-2); }
  .kind { color: var(--muted); text-transform: uppercase; font-size: var(--fs-caption); }
  time { color: var(--muted); white-space: nowrap; }
  button { border: 0; background: none; color: inherit; font: inherit; padding: 0; cursor: pointer; text-align: left; }
  button:focus-visible, .filters button:focus-visible { outline: 2px solid var(--ring); outline-offset: 2px; }
</style>
