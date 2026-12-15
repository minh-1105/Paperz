import { describe, expect, it } from "vitest";
import {
  NO_PROJECT,
  PROJECT_KEY,
  loadProjectState,
  parentDirs,
  saveProjectState,
  toggleDir,
} from "./projectState";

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

describe("project state", () => {
  it("round-trips", () => {
    const storage = memory();
    const state = { projectId: "thesis", file: "sections/a.tex", open: ["sections"] };
    saveProjectState(state, storage);
    expect(loadProjectState(storage)).toEqual(state);
  });

  it("falls back on bad values", () => {
    const storage = memory();
    expect(loadProjectState(storage)).toEqual(NO_PROJECT);
    storage.setItem(PROJECT_KEY, "{oops");
    expect(loadProjectState(storage)).toEqual(NO_PROJECT);
    storage.setItem(PROJECT_KEY, JSON.stringify({ projectId: 3, file: "a.tex", open: ["x"] }));
    expect(loadProjectState(storage)).toEqual(NO_PROJECT);
    storage.setItem(PROJECT_KEY, JSON.stringify({ projectId: "p", file: 1, open: ["x", 2] }));
    expect(loadProjectState(storage)).toEqual({ projectId: "p", file: null, open: ["x"] });
  });

  it("toggles folders and lists a file's folders", () => {
    const state = { projectId: "p", file: null, open: ["a"] };
    expect(toggleDir(state, "a").open).toEqual([]);
    expect(toggleDir(state, "b").open).toEqual(["a", "b"]);
    expect(parentDirs("a/b/c.tex")).toEqual(["a", "a/b"]);
    expect(parentDirs("main.tex")).toEqual([]);
  });
});
