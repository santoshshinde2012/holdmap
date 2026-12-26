<script lang="ts">
  // Quality of one skill: whether a loader would accept it, then whether it is good or best.
  // The desktop app loads the file for the body metrics. The instruction text is not kept.
  import type { AgentSkill } from "../../../lib/types";
  import { skillGroups, skillMark, skillSummary, type SkillMetric } from "../../../lib/skill-quality";
  import { qualityStore } from "../../../lib/skill-quality-store.svelte";

  let { skill }: { skill: AgentSkill } = $props();
  // The header preview paints immediately. A loaded file replaces it. The instruction text is not kept.
  const quality = $derived(qualityStore.qualityFor(skill));
  const waiting = $derived(qualityStore.pending && !qualityStore.fromFile(skill.id));
  const desktop = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
  const groups = $derived(skillGroups(quality));
  const word = (metric: SkillMetric) => metric.state === "fail" ? "Change" : metric.state === "pass" ? "Ready" : skillMark(metric);

  $effect(() => {
    qualityStore.preview([skill]);
    void qualityStore.load();
  });
</script>

<section class="quality" aria-label="Skill quality">
  <div class="card">
    <div class="head">
      <h4>Skill quality</h4>
      <span class="verdict {quality.verdict}">{quality.label}</span>
    </div>
    <p>{skillSummary(quality)}</p>
    {#if waiting}<p class="wait">Checking the instruction body…</p>{/if}
    {#each groups as group (group.title)}
      <h5>{group.title}</h5>
      <ul>
        {#each group.metrics as metric (metric.id)}
          <li class={metric.state}>
            <span class="name">{metric.label}</span>
            <span class="mark">{word(metric)}</span>
            {#if metric.state !== "pass"}<span class="detail">{metric.detail}</span>{/if}
          </li>
        {/each}
      </ul>
    {/each}
  </div>
  {#if desktop && qualityStore.error}<p class="err" role="alert">{qualityStore.error}</p>{/if}
</section>

<style>
  .quality { margin-top: 14px; }
  .card { display: grid; gap: 8px; padding: 12px 14px; border-radius: 12px; background: color-mix(in srgb, var(--k, var(--tone-amber)) 8%, var(--surface-2)); }
  .head { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
  h4 { margin: 0; font-size: var(--fs-caption); line-height: var(--lh-caption); letter-spacing: var(--ls-label); text-transform: uppercase; color: var(--muted); font-weight: var(--fw-semibold); }
  .verdict { padding: 2px 8px; border-radius: 999px; background: var(--surface); font-size: var(--fs-caption); font-weight: var(--fw-semibold); }
  .blocked { color: var(--warn); }
  .loads { color: var(--text); }
  .good { color: var(--ok); }
  .best { color: var(--k, var(--accent)); }
  p { margin: 0; font-size: var(--fs-body-sm); line-height: var(--lh-body-sm); color: var(--text); }
  .wait { color: var(--muted); }
  h5 { margin: 4px 0 0; font-size: var(--fs-caption); line-height: var(--lh-caption); letter-spacing: var(--ls-label); text-transform: uppercase; color: var(--muted); font-weight: var(--fw-semibold); }
  ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 2px; }
  li { display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: 1px 8px; align-items: baseline; }
  .name { color: var(--text); font-size: var(--fs-body-sm); line-height: var(--lh-body-sm); }
  .mark { color: var(--muted); font-size: var(--fs-caption); line-height: var(--lh-caption); }
  .pass .mark { color: var(--ok); }
  .fail .mark { color: var(--warn); font-weight: var(--fw-semibold); }
  .detail { grid-column: 1 / -1; color: var(--text-2); font-size: var(--fs-caption); line-height: var(--lh-caption); }
  .fail .detail { color: var(--text); }
  .err { margin: 8px 0 0; color: var(--warn); font-size: var(--fs-caption); }
</style>
