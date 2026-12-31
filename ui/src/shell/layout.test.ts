import { beforeEach, describe, expect, it } from "vitest";
import {
  DEFAULT_SHELL,
  SHELL_KEY,
  type ShellState,
  clampPanelWidth,
  clampSplit,
  fitFor,
  loadShell,
  panelForMode,
  saveShell,
  shownLayout,
} from "./layout";

class MemoryStorage implements Storage {
  private items = new Map<string, string>();
  get length() {
    return this.items.size;
  }
  clear() {
    this.items.clear();
  }
  getItem(key: string) {
    return this.items.get(key) ?? null;
  }
  key(index: number) {
    return [...this.items.keys()][index] ?? null;
  }
  removeItem(key: string) {
    this.items.delete(key);
  }
  setItem(key: string, value: string) {
    this.items.set(key, value);
  }
}

let storage: MemoryStorage;
beforeEach(() => {
  storage = new MemoryStorage();
});

describe("loadShell", () => {
  it("gives the defaults when nothing is stored", () => {
    expect(loadShell(storage)).toEqual(DEFAULT_SHELL);
  });

  it("round-trips a saved state", () => {
    const state: ShellState = {
      mode: "write",
      panel: "files",
      panelOpen: false,
      panelWidth: 333,
      split: { read: 30, write: 70 },
      layout: "right",
    };
    saveShell(state, storage);
    expect(loadShell(storage)).toEqual(state);
  });

  it("gives the defaults for a value that is not a JSON object", () => {
    for (const bad of ["{oops", "null", "[]", "42"]) {
      storage.setItem(SHELL_KEY, bad);
      expect(loadShell(storage)).toEqual(DEFAULT_SHELL);
    }
  });

  it("repairs each bad field on its own", () => {
    storage.setItem(
      SHELL_KEY,
      JSON.stringify({
        mode: "edit",
        panelWidth: 9999,
        split: { read: -5 },
        layout: "middle",
        panelOpen: "yes",
      }),
    );
    const state = loadShell(storage);
    expect(state.mode).toBe("read");
    expect(state.panelWidth).toBe(420);
    expect(state.split).toEqual({ read: 20, write: 50 });
    expect(state.layout).toBe("both");
    expect(state.panelOpen).toBe(false);
  });

  it("keeps the panel in step with the mode", () => {
    storage.setItem(SHELL_KEY, JSON.stringify({ mode: "write", panel: "contents" }));
    expect(loadShell(storage).panel).toBe("files");
  });
});

describe("clamps", () => {
  it("clamps the panel width", () => {
    expect(clampPanelWidth(100)).toBe(180);
    expect(clampPanelWidth(500)).toBe(420);
    expect(clampPanelWidth(250.6)).toBe(251);
    expect(clampPanelWidth(NaN)).toBe(260);
  });

  it("clamps the split", () => {
    expect(clampSplit(10)).toBe(20);
    expect(clampSplit(95)).toBe(80);
    expect(clampSplit(NaN)).toBe(50);
  });
});

describe("panelForMode", () => {
  it("swaps contents and files, keeps the library", () => {
    expect(panelForMode("contents", "write")).toBe("files");
    expect(panelForMode("files", "read")).toBe("contents");
    expect(panelForMode("library", "write")).toBe("library");
  });
});

describe("saveShell", () => {
  it("does not throw when storage refuses", () => {
    const full = new MemoryStorage();
    full.setItem = () => {
      throw new Error("quota");
    };
    expect(() => saveShell(DEFAULT_SHELL, full)).not.toThrow();
  });

  it("keeps the set-aside panel in read mode and swaps it for files in write mode", () => {
    expect(panelForMode("setAside", "read")).toBe("setAside");
    expect(panelForMode("setAside", "write")).toBe("files");
    const storage = new Map<string, string>();
    const fake = {
      getItem: (k: string) => storage.get(k) ?? null,
      setItem: (k: string, v: string) => void storage.set(k, v),
    } as unknown as Storage;
    fake.setItem("paperz.shell", JSON.stringify({ mode: "read", panel: "setAside" }));
    expect(loadShell(fake).panel).toBe("setAside");
    fake.setItem("paperz.shell", JSON.stringify({ mode: "write", panel: "setAside" }));
    expect(loadShell(fake).panel).toBe("files");
  });

  it("keeps Search and Glossary in both modes", () => {
    for (const panel of ["search", "glossary"] as const) {
      expect(panelForMode(panel, "read")).toBe(panel);
      expect(panelForMode(panel, "write")).toBe(panel);
      const storage = new MemoryStorage();
      storage.setItem("paperz.shell", JSON.stringify({ mode: "write", panel }));
      expect(loadShell(storage).panel).toBe(panel);
    }
  });
});

describe("narrow windows", () => {
  it("sorts the app's width into wide, medium and narrow", () => {
    expect(fitFor(899)).toBe("narrow");
    expect(fitFor(900)).toBe("medium");
    expect(fitFor(1099)).toBe("medium");
    expect(fitFor(1100)).toBe("wide");
  });

  it("shows one pane when narrow, and the chosen layout otherwise", () => {
    expect(shownLayout("both", "wide", "left", "read", "right")).toBe("both");
    expect(shownLayout("both", "medium", null, "read", "right")).toBe("both");
    // Narrow: the translation in read mode, the editor in write mode, unless a side was picked.
    expect(shownLayout("both", "narrow", null, "read", "right")).toBe("right");
    expect(shownLayout("both", "narrow", null, "read", "left")).toBe("left");
    expect(shownLayout("both", "narrow", null, "write", "right")).toBe("left");
    expect(shownLayout("both", "narrow", "right", "write", "right")).toBe("right");
    expect(shownLayout("left", "narrow", null, "read", "right")).toBe("left");
    expect(shownLayout("left", "narrow", "right", "read", "right")).toBe("right");
  });

  it("starts with the panel closed whatever was stored", () => {
    const storage = new Map<string, string>();
    const fake = {
      getItem: (k: string) => storage.get(k) ?? null,
      setItem: (k: string, v: string) => void storage.set(k, v),
    } as unknown as Storage;
    fake.setItem(SHELL_KEY, JSON.stringify({ mode: "write", panel: "files", panelOpen: true }));
    expect(loadShell(fake)).toMatchObject({ mode: "write", panel: "files", panelOpen: false });
    expect(DEFAULT_SHELL.panelOpen).toBe(false);
  });
});
