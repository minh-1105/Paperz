import { describe, expect, it } from "vitest";
import { fromEditorDoc, missingIds, placeholderIds, toEditorDoc } from "./tokens";

describe("editor document", () => {
  it("turns tokens into placeholder nodes", () => {
    expect(toEditorDoc("a ⟦M1⟧ b ⟦C2⟧")).toEqual({
      type: "doc",
      content: [
        {
          type: "paragraph",
          content: [
            { type: "text", text: "a " },
            { type: "placeholder", attrs: { id: "M1" } },
            { type: "text", text: " b " },
            { type: "placeholder", attrs: { id: "C2" } },
          ],
        },
      ],
    });
  });

  it("gives an empty paragraph for empty text", () => {
    expect(toEditorDoc("")).toEqual({ type: "doc", content: [{ type: "paragraph" }] });
  });

  it.each(["", "⟦M1⟧⟦M1⟧", "x\ny", "⟦bad⟧ text", "plain", "end ⟦K3⟧"])(
    "round-trips %j",
    (text) => {
      expect(fromEditorDoc(toEditorDoc(text))).toBe(text);
    },
  );

  it("keeps a malformed token as text", () => {
    expect(toEditorDoc("⟦bad⟧").content[0].content).toEqual([{ type: "text", text: "⟦bad⟧" }]);
  });
});

describe("formatting marks", () => {
  it("are atoms too, the closing one with its slash, and round-trip", () => {
    const text = "Ta ⟦F1⟧đề xuất⟦/F1⟧ ⟦M1⟧.";
    expect(placeholderIds(text)).toEqual(["F1", "/F1", "M1"]);
    expect(fromEditorDoc(toEditorDoc(text))).toBe(text);
    expect(missingIds("A ⟦F1⟧b⟦/F1⟧.", "A ⟦F1⟧b.")).toEqual(["/F1"]);
  });

  it("only formatting marks close", () => {
    expect(placeholderIds("⟦/M1⟧ ⟦/F0⟧")).toEqual([]);
  });
});

describe("placeholder ids", () => {
  it("lists ids in order with repeats", () => {
    expect(placeholderIds("⟦M1⟧ x ⟦C1⟧ ⟦M1⟧")).toEqual(["M1", "C1", "M1"]);
  });

  it("finds the ones missing from a translation, as a multiset", () => {
    expect(missingIds("⟦M1⟧ ⟦M1⟧ ⟦C1⟧", "⟦M1⟧")).toEqual(["M1", "C1"]);
    expect(missingIds("⟦M1⟧", "⟦M1⟧ ⟦M1⟧")).toEqual([]);
  });
});
