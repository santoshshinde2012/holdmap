// Preview of a skill's quality from the header the inventory already kept.
// The desktop app, CLI and MCP score the file itself in holdmap-core. This preview is what the
// browser can say before that file is loaded, using the same bands.

export type SkillVerdict = "blocked" | "loads" | "good" | "best";

export interface SkillLoad {
  header_ok: boolean;
  folder: string;
  declared_name: string | null;
  name_rejected: boolean;
  description: string | null;
  description_chars: number;
  description_rejected: boolean;
  body_lines: number;
  has_example: boolean;
  max_link_depth: number;
  truncated: boolean;
}

export interface SkillQualityInput {
  folder: string;
  declaredName: string | null;
  description: string | null;
  /** Facts from the skill file. Absent means the body has not been loaded. */
  load?: SkillLoad | null;
}

export interface SkillMetric {
  id: string;
  label: string;
  state: "pass" | "fail" | "unknown";
  detail: string;
}

export interface SkillQuality {
  verdict: SkillVerdict;
  label: string;
  metrics: SkillMetric[];
}

const VERDICT_LABEL: Record<SkillVerdict, string> = {
  blocked: "Won't load",
  loads: "Loads",
  good: "Good",
  best: "Best",
};

/** One sentence for the verdict. The checks stay in the metrics. */
export function skillSummary(quality: SkillQuality): string {
  const hidden = quality.metrics.some((metric) => metric.id === "specific" && metric.state === "unknown");
  const bodyUnchecked = quality.metrics.some((metric) => metric.id === "lines" && metric.state === "unknown");
  switch (quality.verdict) {
    case "blocked":
      return "A loader would reject this file.";
    case "loads":
      return hidden
        ? "A loader would accept this file. The description stays hidden."
        : "A loader would accept this file.";
    case "good":
      return bodyUnchecked
        ? "The description is specific enough. The instruction body has not been checked."
        : "The description is specific enough.";
    case "best":
      return "A loader would accept this file, and the writing follows the authoring guide.";
  }
}

const GROUPS: [string, string[]][] = [
  ["To load", ["header", "fields", "name", "folder", "description"]],
  ["To be chosen", ["specific", "when", "person"]],
  ["To be best", ["lines", "example", "depth"]],
];

export interface SkillGroup {
  title: string;
  metrics: SkillMetric[];
}

/** The metrics, in the order a person edits them: load, then choice, then the body. */
export function skillGroups(quality: SkillQuality): SkillGroup[] {
  const byId = new Map(quality.metrics.map((metric) => [metric.id, metric]));
  const used = new Set<string>();
  const groups: SkillGroup[] = [];
  for (const [title, ids] of GROUPS) {
    const metrics = ids.flatMap((id) => {
      const metric = byId.get(id);
      if (!metric) return [];
      used.add(id);
      return [metric];
    });
    if (metrics.length) groups.push({ title, metrics });
  }
  const rest = quality.metrics.filter((metric) => !used.has(metric.id));
  if (rest.length) groups.push({ title: "Also", metrics: rest });
  return groups;
}

/** Every metric the person still has to edit, in the order the groups show them. */
export function skillChange(quality: SkillQuality): string | null {
  const fails = quality.metrics.filter((metric) => metric.state === "fail");
  if (!fails.length) return null;
  return fails.map((metric) => metric.label).join(" · ");
}

/** The word in front of a check. Unknown is either hidden text or a check that was not run. */
export function skillMark(metric: SkillMetric): string {
  if (metric.state === "pass") return "Pass";
  if (metric.state === "fail") return "Fix";
  return /not displayed|not judged/i.test(metric.detail) ? "Not judged" : "Not checked";
}

const NAME = /^[\p{Ll}0-9]+(?:-[\p{Ll}0-9]+)*$/u;

/** A declared name a compliant loader accepts, including lowercase letters outside ASCII. */
export function specName(name: string): boolean {
  const count = [...name].length;
  return count >= 1 && count <= 64 && NAME.test(name);
}

function saysWhen(description: string): boolean {
  return /\b(use when|when|before)\b/i.test(description);
}

function thirdPerson(description: string): boolean {
  return !/^\s*(I|You)\b/.test(description) && !/\b(I can|I will|you can|you should)\b/i.test(description);
}

function vague(description: string): boolean {
  return description.trim().length < 25 || /^(helps? with|processes data|does stuff)\b/i.test(description.trim());
}

/**
 * Score a skill. Loading requires a spec-valid name that matches the folder and a description
 * a loader can keep. Good adds a specific, third-person description that says when to use it.
 * Best adds a short body, an example, and references at most one folder deep.
 */
export function assessSkill(input: SkillQualityInput): SkillQuality {
  const load = input.load ?? null;
  const folder = load?.folder || input.folder;
  const declared = load ? load.declared_name : input.declaredName;
  const description = load ? load.description : input.description;
  const chars = load ? load.description_chars : (description?.length ?? 0);
  const metrics: SkillMetric[] = [];

  if (load && !load.header_ok) {
    metrics.push({ id: "header", label: "Header", state: "fail", detail: "The file has no skill header a loader can read." });
  }

  const namePass = !!declared && specName(declared);
  metrics.push({
    id: "name",
    label: "Name",
    state: namePass ? "pass" : "fail",
    detail: namePass
      ? `${declared} can be loaded.`
      : load?.name_rejected
        ? "The name was left out because it is not safe to keep."
        : "A loader needs a lowercase name of up to 64 letters, numbers and hyphens.",
  });

  const folderPass = namePass && declared === folder;
  metrics.push({
    id: "folder",
    label: "Folder",
    state: folderPass ? "pass" : "fail",
    detail: folderPass ? `The name matches the ${folder} folder.` : `The name has to match the ${folder} folder.`,
  });

  const descriptionPass = !!description && chars >= 1 && chars <= 1024 && !(load?.description_rejected);
  metrics.push({
    id: "description",
    label: "Description",
    state: descriptionPass ? "pass" : "fail",
    detail: descriptionPass
      ? chars > (description?.length ?? 0)
        ? `${chars} characters. The display keeps the first 300.`
        : `${chars} ${chars === 1 ? "character" : "characters"}.`
      : load?.description_rejected
        ? chars > 1024
          ? `${chars} characters. A loader keeps at most 1024.`
          : "The description was left out because it looks like a secret, a URL, or markup."
        : "A loader needs a description of what the skill does.",
  });

  const loads = (!load || load.header_ok) && namePass && folderPass && descriptionPass;
  const text = description ?? "";
  const specific = descriptionPass && !vague(text) && (text.length >= 40 || chars >= 40);
  const when = descriptionPass && saysWhen(text);
  const person = descriptionPass && thirdPerson(text);
  metrics.push(
    { id: "specific", label: "Specific", state: !descriptionPass ? "fail" : specific ? "pass" : "fail", detail: specific ? "The description says what the skill does." : "Say what the skill does in a sentence of its own, not a vague label." },
    { id: "when", label: "When to use it", state: !descriptionPass ? "fail" : when ? "pass" : "fail", detail: when ? "The description says when the skill should be used." : "Add when to use it, so an agent can choose this skill." },
    { id: "person", label: "Third person", state: !descriptionPass ? "fail" : person ? "pass" : "fail", detail: person ? "The description is written in the third person." : "Write the description about the skill, not as “I” or “you”." },
  );

  const good = loads && specific && when && person;
  const body = bodyMetrics(load);
  metrics.push(...body);

  const bodyKnown = load !== null && !load.truncated;
  const bodyPass = bodyKnown && body.every((metric) => metric.state === "pass");
  const verdict: SkillVerdict = !loads ? "blocked" : !good ? "loads" : bodyPass ? "best" : "good";
  return { verdict, label: VERDICT_LABEL[verdict], metrics };
}

function bodyMetrics(load: SkillLoad | null): SkillMetric[] {
  if (!load || !load.header_ok) {
    return [
      unknown("lines", "Length", "Load the skill file to count its instructions."),
      unknown("example", "Example", "Load the skill file to look for an example."),
      unknown("depth", "References", "Load the skill file to check how deep its references go."),
    ];
  }
  if (load.truncated && load.body_lines <= 500 && load.max_link_depth <= 1) {
    const note = "The file is longer than 64 KiB, so this covers only its start.";
    return [
      { id: "lines", label: "Length", state: "unknown", detail: note },
      { id: "example", label: "Example", state: load.has_example ? "pass" : "unknown", detail: load.has_example ? "An example is in the part that was read." : note },
      { id: "depth", label: "References", state: "unknown", detail: note },
    ];
  }
  return [
    {
      id: "lines",
      label: "Length",
      state: load.body_lines <= 500 ? "pass" : "fail",
      detail: load.body_lines <= 500 ? `${load.body_lines} instruction lines.` : `${load.body_lines} instruction lines. Keep the body under 500 and move the rest to another file.`,
    },
    {
      id: "example",
      label: "Example",
      state: load.has_example ? "pass" : "fail",
      detail: load.has_example ? "The body includes an example." : "Add an Example section, or one concrete “for example”.",
    },
    {
      id: "depth",
      label: "References",
      state: load.max_link_depth <= 1 ? "pass" : "fail",
      detail: load.max_link_depth <= 1 ? "References stay in the skill folder or one folder down." : "A reference goes more than one folder down. Move it up.",
    },
  ];
}

function unknown(id: string, label: string, detail: string): SkillMetric {
  return { id, label, state: "unknown", detail };
}
