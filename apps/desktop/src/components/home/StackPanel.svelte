<script lang="ts">
  import * as api from "../../lib/api";
  import { Button } from "../ui";
  let { stacks = [], onreview }: { stacks?: api.StackView[]; onreview?: (file: string, action: "start" | "stop" | "restart") => void } = $props();
</script>

{#if stacks.length}
  <section class="stacks" aria-label="Project stacks">
    {#each stacks as stack (stack.file)}
      <article>
        <header><b>{stack.name}</b><small>{stack.trusted ? "trusted" : "not trusted"}</small></header>
        <p class="path" title={stack.file}>{stack.file}</p>
        {#if !stack.trusted}
          <p class="why">{stack.trustReason ?? "This stack file is not trusted yet."} Review the file path, then fix ownership or permissions the same way the CLI requires.</p>
        {/if}
        <ul>
          {#each stack.services as service (service.name)}
            <li>{service.name}{#if service.port}&nbsp;· :{service.port}{/if} · {service.state}</li>
          {/each}
        </ul>
        {#if stack.trusted}
          <div class="acts">
            <Button size="xs" onclick={() => onreview?.(stack.file, "start")}>Start…</Button>
            <Button size="xs" onclick={() => onreview?.(stack.file, "stop")}>Stop…</Button>
            <Button size="xs" onclick={() => onreview?.(stack.file, "restart")}>Restart…</Button>
          </div>
        {:else}
          <div class="acts">
            <Button size="xs" onclick={() => onreview?.(stack.file, "start")}>Review trust</Button>
          </div>
        {/if}
      </article>
    {/each}
  </section>
{/if}

<style>
  .stacks { display: grid; gap: 10px; }
  article { border: 1px solid var(--border); border-radius: var(--r-lg); padding: 10px 12px; background: var(--surface); }
  header { display: flex; justify-content: space-between; gap: 8px; font-size: var(--fs-body-sm); }
  small { color: var(--muted); font-size: var(--fs-caption); }
  .path, .why { margin: 4px 0 0; color: var(--muted); font-size: var(--fs-caption); line-height: var(--lh-caption); overflow-wrap: anywhere; }
  ul { margin: 6px 0; padding: 0; list-style: none; color: var(--text-2); font-size: var(--fs-caption); }
  .acts { display: flex; gap: 6px; flex-wrap: wrap; }
</style>
