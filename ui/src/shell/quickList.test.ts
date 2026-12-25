import { describe, expect, it } from "vitest";
import type { FileEntry, PaperSummary, ProjectMeta, SectionSummary } from "../api/generated";
import { buildItems, entryOf, rankItems, type QuickItem, type QuickSources } from "./quickList";
import type { RecentEntry } from "./recent";

const paper = (doc_id: string, title: string): PaperSummary => ({
  doc_id,
  title,
  authors: ["A. One", "B. Two", "C. Three", "D. Four"],
  source_kind: "arxiv_latex",
  source_ref: doc_id,
  created_at: "2026-12-14T00:00:00Z",
  updated_at: "2026-12-14T00:00:00Z",
  translatable_blocks: 1,
  translated_blocks: 0,
  needs_review: 0,
});

const project = (id: string, name: string, source_doc?: string): ProjectMeta => ({
  id,
  name,
  created_at: "2026-12-14T00:00:00.000Z",
  main_file: "main.tex",
  engine: "xe_latex",
  source_doc,
});

const file = (path: string): FileEntry => ({ path, kind: "file", size: 10 });
const dir = (path: string): FileEntry => ({ path, kind: "dir", size: 0 });

const section = (id: string, heading: string): SectionSummary => ({
  id,
  heading,
  level: 1,
  translatable_blocks: 1,
  translated_blocks: 0,
  needs_review: 0,
});

function sources(over: Partial<QuickSources> = {}): QuickSources {
  return {
    papers: [paper("p1", "Attention Is All You Need"), paper("p2", "Phương pháp mới")],
    projects: [project("thesis", "Thesis"), project("attn", "Attention bản dịch", "p1")],
    openProject: {
      id: "thesis",
      tree: [dir("figs"), file("figs/plot.pdf"), file("main.tex"), file("attn-notes.tex")],
    },
    otherTrees: {},
    openPaper: {
      docId: "p1",
      title: "Attention Is All You Need",
      sections: [section("s1", "Introduction"), section("s2", ""), section("s3", "ATN layers")],
    },
    recent: [],
    ...over,
  };
}

const ids = (rows: { item: QuickItem }[]) => rows.map((r) => `${r.item.kind}:${r.item.id}`);

describe("buildItems", () => {
  it("lists the open project's files, not its folders, with name and folder", () => {
    const items = buildItems(sources());
    const files = items.filter((i) => i.kind === "file");
    expect(files.map((f) => f.id)).toEqual(["figs/plot.pdf", "main.tex", "attn-notes.tex"]);
    expect(files[0]).toMatchObject({ name: "plot.pdf", detail: "figs", projectId: "thesis" });
    expect(files[1]).toMatchObject({ name: "main.tex", detail: "" });
  });

  it("lists another project's file only when it is recent and still there", () => {
    const recent: RecentEntry[] = [
      { kind: "file", id: "main.tex", projectId: "attn" },
      { kind: "file", id: "gone.tex", projectId: "attn" },
    ];
    const items = buildItems(
      sources({ recent, otherTrees: { attn: [file("main.tex"), file("other.tex")] } }),
    );
    const attn = items.filter((i) => i.kind === "file" && i.projectId === "attn");
    expect(attn.map((f) => f.id)).toEqual(["main.tex"]);
  });

  it("names a project's paper and a paper's first three authors, and skips untitled sections", () => {
    const items = buildItems(sources());
    expect(items.find((i) => i.kind === "project" && i.id === "attn")?.detail).toBe(
      "Attention Is All You Need",
    );
    expect(items.find((i) => i.kind === "paper" && i.id === "p1")?.detail).toBe(
      "A. One, B. Two, C. Three",
    );
    const sections = items.filter((i) => i.kind === "section");
    expect(sections.map((s) => s.id)).toEqual(["s1", "s3"]);
    expect(sections[0]).toMatchObject({ docId: "p1", detail: "Attention Is All You Need" });
  });
});

describe("buildItems with decomposed text", () => {
  it("composes names, so marks fall on the letters shown", () => {
    const nfd = "Phương pháp".normalize("NFD");
    const items = buildItems(sources({ papers: [paper("p9", nfd)], projects: [], openPaper: null }));
    expect(items[0]?.name).toBe("Phương pháp");
    expect(rankItems(items, "phap", [], null)[0]?.marks).toEqual([7, 8, 9, 10]);
  });
});

describe("rankItems", () => {
  it("with no query lists recent first without the open item, then files, then sections", () => {
    const recent: RecentEntry[] = [
      { kind: "paper", id: "p1" },
      { kind: "project", id: "attn" },
      { kind: "file", id: "main.tex", projectId: "thesis" },
    ];
    const s = sources({ recent });
    const rows = rankItems(buildItems(s), "", recent, { kind: "paper", id: "p1" });
    expect(ids(rows)).toEqual([
      "project:attn",
      "file:main.tex",
      "file:figs/plot.pdf",
      "file:attn-notes.tex",
      "section:s1",
      "section:s3",
    ]);
    expect(rankItems(buildItems(s), "", recent, null, 2)).toHaveLength(2);
  });

  it("skips recent entries that are gone", () => {
    const recent: RecentEntry[] = [
      { kind: "paper", id: "deleted" },
      { kind: "paper", id: "p2" },
    ];
    const rows = rankItems(buildItems(sources({ recent })), "", recent, null);
    expect(ids(rows)[0]).toBe("paper:p2");
    expect(ids(rows)).not.toContain("paper:deleted");
  });

  it("keeps the project row when its open file is the current item", () => {
    const recent: RecentEntry[] = [
      { kind: "file", id: "main.tex", projectId: "thesis" },
      { kind: "project", id: "thesis" },
    ];
    const rows = rankItems(buildItems(sources({ recent })), "", recent, {
      kind: "file",
      id: "main.tex",
      projectId: "thesis",
    });
    expect(ids(rows)[0]).toBe("project:thesis");
    expect(ids(rows)).not.toContain("file:main.tex");
  });

  it("puts the open file's project after the other recent items", () => {
    const recent: RecentEntry[] = [
      { kind: "file", id: "main.tex", projectId: "thesis" },
      { kind: "project", id: "thesis" },
      { kind: "paper", id: "p1" },
    ];
    const rows = rankItems(buildItems(sources({ recent })), "", recent, {
      kind: "file",
      id: "main.tex",
      projectId: "thesis",
    });
    expect(ids(rows).slice(0, 2)).toEqual(["paper:p1", "project:thesis"]);
  });

  it("breaks ties by recent use, then by kind", () => {
    const items = buildItems(sources());
    const plain = rankItems(items, "att", [], null);
    expect(ids(plain).indexOf("paper:p1")).toBeLessThan(ids(plain).indexOf("file:attn-notes.tex"));
    const recent: RecentEntry[] = [{ kind: "file", id: "attn-notes.tex", projectId: "thesis" }];
    const boosted = rankItems(items, "att", recent, null);
    expect(ids(boosted).indexOf("file:attn-notes.tex")).toBeLessThan(
      ids(boosted).indexOf("paper:p1"),
    );
  });

  it("puts a word-prefix match above a scattered one", () => {
    const rows = rankItems(buildItems(sources()), "atn", [], null);
    expect(ids(rows)).toContain("paper:p1");
    expect(ids(rows).indexOf("section:s3")).toBeLessThan(ids(rows).indexOf("paper:p1"));
  });

  it("finds a file by its folder, without marks in the name", () => {
    const rows = rankItems(buildItems(sources()), "figs", [], null);
    const plot = rows.find((r) => r.item.id === "figs/plot.pdf");
    expect(plot?.marks).toEqual([]);
  });

  it("marks the matched letters of the name", () => {
    const rows = rankItems(buildItems(sources()), "phuong", [], null);
    expect(rows[0]?.item.id).toBe("p2");
    expect(rows[0]?.marks).toEqual([0, 1, 2, 3, 4, 5]);
  });
});

describe("entryOf", () => {
  it("records papers, projects and files, not sections", () => {
    const items = buildItems(sources());
    const f = items.find((i) => i.kind === "file");
    expect(f && entryOf(f)).toEqual({ kind: "file", id: "figs/plot.pdf", projectId: "thesis" });
    const s = items.find((i) => i.kind === "section");
    expect(s && entryOf(s)).toBeNull();
  });
});
