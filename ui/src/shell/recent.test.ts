import { describe, expect, it } from "vitest";
import {
  RECENT_KEY,
  RECENT_MAX,
  lastFileOf,
  loadRecent,
  recordRecent,
  sameEntry,
  type RecentEntry,
} from "./recent";

function memory(): Storage {
  const map = new Map<string, string>();
  return {
    get length() {
      return map.size;
    },
    clear: () => map.clear(),
    getItem: (k) => map.get(k) ?? null,
    key: (i) => [...map.keys()][i] ?? null,
    removeItem: (k) => void map.delete(k),
    setItem: (k, v) => void map.set(k, v),
  };
}

const all = () => true;

describe("recent list", () => {
  it("keeps the newest first and moves a repeated entry to the front", () => {
    const s = memory();
    recordRecent({ kind: "paper", id: "a" }, all, s);
    recordRecent({ kind: "project", id: "p" }, all, s);
    recordRecent({ kind: "file", id: "main.tex", projectId: "p" }, all, s);
    const list = recordRecent({ kind: "paper", id: "a" }, all, s);
    expect(list).toEqual([
      { kind: "paper", id: "a" },
      { kind: "file", id: "main.tex", projectId: "p" },
      { kind: "project", id: "p" },
    ]);
    expect(loadRecent(s)).toEqual(list);
  });

  it(`keeps at most ${RECENT_MAX}`, () => {
    const s = memory();
    for (let i = 0; i < 25; i++) recordRecent({ kind: "paper", id: `p${i}` }, all, s);
    const list = loadRecent(s);
    expect(list).toHaveLength(RECENT_MAX);
    expect(list[0]).toEqual({ kind: "paper", id: "p24" });
    expect(list).not.toContainEqual({ kind: "paper", id: "p4" });
  });

  it("drops entries `keep` rejects on the next write", () => {
    const s = memory();
    recordRecent({ kind: "paper", id: "gone" }, all, s);
    const list = recordRecent({ kind: "paper", id: "b" }, (e) => e.id !== "gone", s);
    expect(list).toEqual([{ kind: "paper", id: "b" }]);
  });

  it("repairs unreadable data", () => {
    const s = memory();
    s.setItem(RECENT_KEY, "not json");
    expect(loadRecent(s)).toEqual([]);
    s.setItem(
      RECENT_KEY,
      JSON.stringify([
        { kind: "paper", id: "a" },
        { kind: "file", id: "x" },
        { kind: "other", id: "y" },
        5,
      ]),
    );
    expect(loadRecent(s)).toEqual([{ kind: "paper", id: "a" }]);
    s.setItem(RECENT_KEY, JSON.stringify({ kind: "paper" }));
    expect(loadRecent(s)).toEqual([]);
  });

  it("tells files apart by project", () => {
    const a: RecentEntry = { kind: "file", id: "main.tex", projectId: "a" };
    const b: RecentEntry = { kind: "file", id: "main.tex", projectId: "b" };
    expect(sameEntry(a, b)).toBe(false);
    expect(sameEntry(a, { ...a })).toBe(true);
    expect(sameEntry({ kind: "paper", id: "x" }, { kind: "project", id: "x" })).toBe(false);
  });

  it("finds the last file opened in a project", () => {
    const list: RecentEntry[] = [
      { kind: "paper", id: "a" },
      { kind: "file", id: "intro.tex", projectId: "p" },
      { kind: "file", id: "main.tex", projectId: "p" },
    ];
    expect(lastFileOf(list, "p")).toBe("intro.tex");
    expect(lastFileOf(list, "q")).toBeNull();
  });
});
