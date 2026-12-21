import { describe, expect, it } from "vitest";
import type { SectionView } from "../api/generated";
import { applySave, sourceOf, startEdit } from "./editing";

const view: SectionView = {
  doc_id: "d",
  section_id: "s1",
  heading: "Background",
  heading_checks: [],
  level: 1,
  blocks: [
    {
      block: { type: "paragraph", id: "s1.b1", text: "We use ⟦M1⟧." },
      checks: [],
      translation: { origin: "human", status: "ok", text: "Dùng ⟦M1⟧." },
    },
    { block: { type: "equation", id: "s1.b2", latex: "a+b" }, checks: [] },
    {
      block: { type: "figure", id: "s1.b3", caption: "A cat." },
      checks: [],
      translation: { origin: "machine", status: "ok", text: "Con mèo." },
    },
    {
      block: {
        type: "figure",
        id: "s1.b4",
        labels: [
          { id: "s1.b4.l1", text: "Epoch", kind: "vector" },
          { id: "s1.b4.l2", text: "Loss", kind: "vector" },
        ],
      },
      checks: [],
      labels: [
        {
          id: "s1.b4.l1",
          checks: [],
          translation: { origin: "human", status: "ok", text: "Vòng" },
        },
        { id: "s1.b4.l2", checks: [] },
      ],
    },
  ],
  placeholders: { M1: { kind: "math_inline", value: "x" } },
  placeholder_text: {},
};

describe("sourceOf", () => {
  it("gives the text each unit is translated from", () => {
    expect(sourceOf(view, "s1.h")).toBe("Background");
    expect(sourceOf(view, "s1.b1")).toBe("We use ⟦M1⟧.");
    expect(sourceOf(view, "s1.b3")).toBe("A cat.");
    expect(sourceOf(view, "s1.b2")).toBeNull();
    expect(sourceOf(view, "s1.b4")).toBeNull();
    expect(sourceOf(view, "s1.b4.l1")).toBe("Epoch");
    expect(sourceOf(view, "s1.b4.l9")).toBeNull();
    expect(sourceOf(view, "s9.b1")).toBeNull();
    expect(sourceOf({ ...view, heading: " " }, "s1.h")).toBeNull();
  });
});

describe("startEdit", () => {
  it("opens a figure label like any unit", () => {
    expect(startEdit(view, "s1.b4.l1")).toMatchObject({
      source: "Epoch",
      initial: "Vòng",
      replaces: "Vòng",
    });
    expect(startEdit(view, "s1.b4.l2")).toMatchObject({ initial: "", replaces: null });
  });

  it("cannot edit equations or unknown units", () => {
    expect(startEdit(view, "s1.b2")).toBeNull();
    expect(startEdit(view, "nope")).toBeNull();
  });

  it("starts from your own translation and replaces it", () => {
    expect(startEdit(view, "s1.b1")).toEqual({
      docId: "d",
      sectionId: "s1",
      blockId: "s1.b1",
      source: "We use ⟦M1⟧.",
      initial: "Dùng ⟦M1⟧.",
      replaces: "Dùng ⟦M1⟧.",
      fromSetAside: null,
      issues: [],
      saving: false,
      conflict: null,
      error: null,
    });
  });

  it("starts from a machine translation without replacing anything human", () => {
    const target = startEdit(view, "s1.b3");
    expect(target?.initial).toBe("Con mèo.");
    expect(target?.replaces).toBeNull();
  });

  it("starts empty for an untranslated heading", () => {
    expect(startEdit(view, "s1.h")?.initial).toBe("");
  });
});

describe("applySave", () => {
  const started = startEdit(view, "s1.b3");
  if (!started) throw new Error("s1.b3 is editable");
  const target = { ...started, saving: true };

  it("closes the editor once saved", () => {
    expect(applySave(target, { outcome: "saved" })).toBeNull();
  });

  it("keeps the editor open with what went wrong", () => {
    expect(applySave(target, { outcome: "kept_human", current: "Khác." })).toMatchObject({
      conflict: "Khác.",
      saving: false,
    });
    expect(
      applySave(target, { outcome: "rejected", issues: [{ kind: "missing", id: "M1" }] }),
    ).toMatchObject({ issues: [{ kind: "missing", id: "M1" }], saving: false, conflict: null });
    expect(applySave(target, { outcome: "empty" })).toMatchObject({ saving: false });
  });
});
