<script lang="ts">
  // Recent port, conflict and trust changes, so Home shows what started without `holdmap watch`.
  let { events = [], onopenentry, onopenagent }: { events?: { at: number; text: string; entryId?: string; agentId?: string }[]; onopenentry?: (id: string) => void; onopenagent?: (id: string) => void } = $props();
</script>

{#if events.length}
  <ol class="timeline" aria-label="What changed">
    {#each events as item (item.at + item.text)}
      <li>
        {#if item.entryId && onopenentry}
          <button type="button" onclick={() => onopenentry(item.entryId!)}>{item.text}</button>
        {:else if item.agentId && onopenagent}
          <button type="button" onclick={() => onopenagent(item.agentId!)}>{item.text}</button>
        {:else}
          <span>{item.text}</span>
        {/if}
      </li>
    {/each}
  </ol>
{/if}

<style>
  .timeline { list-style: none; margin: 0; padding: 0; display: grid; gap: 6px; }
  li { font-size: var(--fs-caption); line-height: var(--lh-caption); color: var(--text-2); }
  button { border: 0; background: none; color: inherit; font: inherit; padding: 0; cursor: pointer; text-align: left; }
  button:focus-visible { outline: 2px solid var(--ring); outline-offset: 2px; }
</style>
