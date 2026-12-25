import { describe, expect, it } from "vitest";
import { fold, fuzzyMatch } from "./fuzzy";

describe("fold", () => {
  it("drops Vietnamese marks, lowers case and reads đ as d", () => {
    expect(fold("Phương Pháp Đo")).toBe("phuong phap do");
  });

  it("keeps one character per input character", () => {
    const text = "Đánh giá mô hình ngôn ngữ";
    expect(fold(text)).toHaveLength(text.length);
  });
});

describe("fuzzyMatch", () => {
  it("finds a Vietnamese title typed without marks", () => {
    const m = fuzzyMatch("phuong phap", "Phương pháp mới");
    expect(m).not.toBeNull();
    expect(m?.marks).toEqual([0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
  });

  it("matches đ with d", () => {
    expect(fuzzyMatch("do", "Đo lường")?.marks).toEqual([0, 1]);
  });

  it("ranks a word prefix above a match inside a word above a scattered one", () => {
    const prefix = fuzzyMatch("att", "Attention Is All")?.score ?? -Infinity;
    const inside = fuzzyMatch("ten", "Attention")?.score ?? -Infinity;
    const scattered = fuzzyMatch("atn", "Attention")?.score ?? -Infinity;
    expect(prefix).toBeGreaterThan(inside);
    expect(inside).toBeGreaterThan(scattered);
    expect(scattered).toBeGreaterThan(-Infinity);
  });

  it("returns null when the letters are not there", () => {
    expect(fuzzyMatch("xyz", "Attention")).toBeNull();
  });

  it("tries the query with its spaces, then without them", () => {
    expect(fuzzyMatch("all you", "Attention Is All You Need")?.marks).toEqual([
      13, 14, 15, 16, 17, 18, 19,
    ]);
    const loose = fuzzyMatch("at need", "Attention Is All You Need");
    expect(loose).not.toBeNull();
    expect(loose?.marks).not.toContain(9);
  });

  it("matches a query typed with combining marks (NFD) against composed text", () => {
    const m = fuzzyMatch("pháp".normalize("NFD"), "Phương pháp mới");
    expect(m?.marks).toEqual([7, 8, 9, 10]);
  });

  it("matches everything with an empty query", () => {
    expect(fuzzyMatch("  ", "Anything")).toEqual({ score: 0, marks: [] });
  });
});
