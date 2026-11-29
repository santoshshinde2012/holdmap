// One place for skill file scores. The header preview paints immediately. The desktop app and
// the local dev collector replace it with the file score. Instruction text is not kept.
import * as api from "./api";
import { useLiveCollector } from "./browser-live";
import { assessSkill, type SkillQuality } from "./skill-quality";
import type { AgentSkill } from "./types";

interface Entry {
  quality: SkillQuality;
  fromFile: boolean;
}

class QualityStore {
  byId = $state<Record<string, Entry>>({});
  pending = $state(false);
  error = $state<string | null>(null);
  private settled = false;
  private loading: Promise<void> | null = null;

  preview(skills: AgentSkill[]) {
    let changed = false;
    const next = { ...this.byId };
    for (const skill of skills) {
      if (next[skill.id]) continue;
      next[skill.id] = {
        fromFile: false,
        quality: assessSkill({
          folder: skill.name,
          declaredName: skill.declared_name ?? null,
          description: skill.description ?? null,
        }),
      };
      changed = true;
    }
    if (changed) this.byId = next;
  }

  qualityFor(skill: AgentSkill): SkillQuality {
    return this.byId[skill.id]?.quality ?? assessSkill({
      folder: skill.name,
      declaredName: skill.declared_name ?? null,
      description: skill.description ?? null,
    });
  }

  fromFile(id: string): boolean {
    return this.byId[id]?.fromFile ?? false;
  }

  /** Load file scores once. The sample demo keeps the header preview. */
  load(): Promise<void> {
    if (this.settled) return Promise.resolve();
    if (!api.isTauri && !useLiveCollector()) {
      this.settled = true;
      return Promise.resolve();
    }
    this.pending = true;
    this.loading ??= this.fetch().finally(() => {
      this.loading = null;
      this.pending = false;
      this.settled = true;
    });
    return this.loading;
  }

  private async fetch() {
    try {
      const rows = await api.skillQualities();
      if (!rows.length) return;
      const next = { ...this.byId };
      for (const row of rows) {
        const { id, ...quality } = row;
        next[id] = { quality, fromFile: true };
      }
      this.byId = next;
      this.error = null;
    } catch (cause) {
      this.error = cause instanceof Error ? cause.message : String(cause);
    }
  }
}

export const qualityStore = new QualityStore();
