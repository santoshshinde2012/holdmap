import { describe, expect, it } from "vitest";
import { assessSkill, skillChange, skillGroups, skillMark, skillSummary, type SkillLoad } from "./skill-quality";

const loaded = (patch: Partial<SkillLoad> = {}): SkillLoad => ({
  header_ok: true,
  folder: "pdf-processing",
  declared_name: "pdf-processing",
  name_rejected: false,
  description: "Extract text from PDFs. Use when the user mentions PDFs.",
  description_chars: "Extract text from PDFs. Use when the user mentions PDFs.".length,
  description_rejected: false,
  body_lines: 40,
  has_example: true,
  max_link_depth: 1,
  truncated: false,
  ...patch,
});

describe("skill quality", () => {
  it("refuses a skill whose name does not match its folder", () => {
    const quality = assessSkill({ folder: "review", declaredName: "Review", description: "Review code before shipping a change to the branch." });
    expect(quality.verdict).toBe("blocked");
    expect(quality.label).toBe("Won't load");
    expect(quality.metrics.find((metric) => metric.id === "folder")?.state).toBe("fail");
  });

  it("calls a loadable skill good when the description says what and when", () => {
    const quality = assessSkill({
      folder: "frontend-checks",
      declaredName: "frontend-checks",
      description: "Check UI behavior, accessibility and responsive layouts before shipping.",
    });
    expect(quality.verdict).toBe("good");
    expect(skillSummary(quality)).toContain("instruction body has not been checked");
    expect(quality.metrics.filter((metric) => metric.state === "fail")).toEqual([]);
    expect(quality.metrics.filter((metric) => metric.id === "lines" || metric.id === "example" || metric.id === "depth").every((metric) => skillMark(metric) === "Not checked")).toBe(true);
  });

  it("stops at loads when the description never says when", () => {
    const quality = assessSkill({
      folder: "code-review",
      declaredName: "code-review",
      description: "Review changes for correctness, regressions and maintainability.",
    });
    expect(quality.verdict).toBe("loads");
    expect(skillChange(quality)).toBe("When to use it");
    expect(skillGroups(quality).map((group) => group.title)).toEqual(["To load", "To be chosen", "To be best"]);
    const shaped = assessSkill({ folder: "review", declaredName: "review", description: "Review code before shipping a change to the branch." });
    shaped.metrics.unshift({ id: "fields", label: "Fields", state: "fail", detail: "A header field has a shape a loader cannot read." });
    expect(skillGroups(shaped)[0].metrics.map((metric) => metric.id)).toContain("fields");
  });

  it("marks a loaded file best only when the body is short, exemplified and shallow", () => {
    const best = assessSkill({ folder: "pdf-processing", declaredName: null, description: null, load: loaded() });
    expect(best.verdict).toBe("best");
    expect(skillSummary(best)).toContain("authoring guide");
    expect(best.metrics.every((metric) => metric.state === "pass")).toBe(true);
    expect(assessSkill({ folder: "pdf-processing", declaredName: null, description: null, load: loaded({ body_lines: 501 }) }).verdict).toBe("good");
    expect(skillChange(assessSkill({ folder: "pdf-processing", declaredName: null, description: null, load: loaded({ body_lines: 501, has_example: false }) }))).toBe("Length · Example");
    expect(assessSkill({ folder: "pdf-processing", declaredName: null, description: null, load: loaded({ max_link_depth: 2 }) }).verdict).toBe("good");
  });
});
