import { act, createEvent, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, onTestFinished, vi } from "vitest";
import "./i18n";
import {
  approveTerm,
  cancelTranslation,
  proposeSectionTerms,
  searchLibrary,
  newProject,
  readProjectFile,
  readProjectBytes,
  projectTree,
  writeProjectFile,
  compileProject,
  newProjectFromPaper,
  newProjectFromSource,
  projectOriginal,
  readOriginalTex,
  syncProjectOriginal,
  deletePaper,
  deleteProject,
  dropSetAside,
  keepLabel,
  reuseDraft,
  saveTranslation,
  translateSection,
  openFolderProject,
  pickFolder,
  pickTexFile,
  scanFolder,
  createProjectDir,
} from "./api/commands";
import type {
  PaperOverview,
  PaperSummary,
  SectionView,
  FileEntry,
  ProjectMeta,
  SetAside,
  StoredTerm,
  TranslateEvent,
} from "./api/generated";
import { EditorView } from "@codemirror/view";
import { App } from "./App";
import { loadPdf } from "./write/pdfjs";

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    minimize: () => Promise.resolve(),
    toggleMaximize: () => Promise.resolve(),
    close: () => Promise.resolve(),
  }),
}));

const paper: PaperSummary = {
  doc_id: "d1",
  title: "Attention Is All You Need",
  authors: [],
  source_kind: "arxiv_latex",
  source_ref: "1706.03762",
  created_at: "2026-12-14T00:00:00Z",
  updated_at: "2026-12-14T00:00:00Z",
  translatable_blocks: 2,
  translated_blocks: 0,
  needs_review: 0,
};

const overview: PaperOverview = {
  doc_id: "d1",
  title: "Attention Is All You Need",
  authors: [],
  source: { kind: "arxiv_latex", ref: "1706.03762" },
  references: 0,
  sections: [
    { id: "s1", heading: "Introduction", level: 1, translatable_blocks: 1, translated_blocks: 0, needs_review: 0 },
    { id: "s2", heading: "Background", level: 1, translatable_blocks: 1, translated_blocks: 0, needs_review: 0 },
  ],
};

const view: SectionView = {
  doc_id: "d1",
  section_id: "s1",
  heading: "Introduction",
  heading_checks: [],
  level: 1,
  blocks: [{ block: { type: "paragraph", id: "s1.b1", text: "Recurrent models." }, checks: [] }],
  placeholders: {},
  placeholder_text: {},
};

// What the library holds: the translation appears once the mocked command "saves" it.
let saved: SectionView = view;
let asides: SetAside[] = [];
let terms: StoredTerm[] = [];
let projects: ProjectMeta[] = [];
let tree: FileEntry[] = [];
const thesis: ProjectMeta = {
  id: "luan-van",
  name: "Luận văn",
  created_at: "2026-12-16T00:00:00.000Z",
  main_file: "main.tex",
  engine: "xe_latex",
};
const pendingTerm = (id: number, source: string): StoredTerm => ({
  id,
  source_term: source,
  target_term: `${source} (vi)`,
  keep_english: false,
  status: "pending",
  note: null,
  proposed_by: "agent:terminology",
  created_at: "2026-12-16T00:00:00Z",
  updated_at: "2026-12-16T00:00:00Z",
});
const oldOne: SetAside = {
  id: 5,
  block_id: "s1.b1",
  section_id: "s1",
  source_text: "Recurrent models, old.",
  translation: { origin: "machine", status: "ok", text: "Mô hình hồi quy cũ." },
  placeholders: {},
  placeholder_text: {},
  created_at: "2026-12-15T00:00:00Z",
};

vi.mock("./api/commands", () => ({
  paperAsset: vi.fn(() => Promise.reject(new Error("not_found"))),
  listPapers: () => Promise.resolve([paper]),
  paperOverview: () => Promise.resolve(overview),
  sectionView: () => Promise.resolve(saved),
  translateSection: vi.fn(),
  cancelTranslation: vi.fn(),
  llmSettings: () =>
    Promise.resolve({
      draft: null,
      careful: null,
      review: null,
      ollama_url: "http://localhost:11434/",
      keys: [{ provider: "openai", set: false }],
    }),
  setModel: vi.fn(),
  setReviewModel: vi.fn(),
  listModels: vi.fn(() => Promise.resolve([])),
  checkModel: vi.fn(),
  setOllamaUrl: vi.fn(),
  setApiKey: vi.fn(),
  deleteApiKey: vi.fn(),
  importArxiv: vi.fn(),
  importDoi: vi.fn(),
  importPdf: vi.fn(),
  saveTranslation: vi.fn(),
  keepLabel: vi.fn(() => Promise.resolve()),
  setAsideList: () => Promise.resolve(asides),
  reuseDraft: vi.fn(),
  dropSetAside: vi.fn(),
  glossaryTerms: () => Promise.resolve(terms),
  addTerm: vi.fn(),
  approveTerm: vi.fn(),
  rejectTerm: vi.fn(),
  deleteTerm: vi.fn(),
  proposeSectionTerms: vi.fn(),
  searchLibrary: vi.fn(),
  agentConnection: () =>
    Promise.resolve({ mcp_server: null, data_dir: "lib", desktop_config: null, code_command: null }),
  texSettings: () =>
    Promise.resolve({
      status: { install: null, engines: [], bibtex: false, biber: false, synctex: false },
      timeout_secs: 60,
    }),
  rediscoverTex: vi.fn(),
  setCompileTimeout: vi.fn(),
  listProjects: () => Promise.resolve(projects),
  newProject: vi.fn(),
  newTexFile: vi.fn(),
  openTexFile: vi.fn(),
  pickTexFile: vi.fn(() => Promise.resolve(null)),
  pickFolder: vi.fn(),
  scanFolder: vi.fn(),
  openFolderProject: vi.fn(),
  pickNewTexFile: vi.fn(() => Promise.resolve(null)),
  projectTree: vi.fn(() => Promise.resolve(tree)),
  readProjectFile: vi.fn(),
  writeProjectFile: vi.fn(),
  createProjectFile: vi.fn(),
  createProjectDir: vi.fn(),
  renameProjectPath: vi.fn(),
  renamePaper: vi.fn(),
  renameProject: vi.fn(),
  deletePaper: vi.fn(() => Promise.resolve()),
  deleteProject: vi.fn(() => Promise.resolve()),
  deleteProjectPath: vi.fn(),
  importProjectFile: vi.fn(),
  pickUpload: vi.fn(),
  compileProject: vi.fn(),
  setProjectEngine: vi.fn(),
  projectPreview: () => Promise.resolve(null),
  paperPdf: () => Promise.resolve(null),
  projectOriginal: vi.fn(),
  readOriginalTex: vi.fn(),
  syncProjectOriginal: vi.fn(),
  projectExistingPdf: () => Promise.resolve(null),
  savePdfToFolder: vi.fn(),
  rebuildProjectOriginal: vi.fn(),
  appVersion: () => Promise.resolve("0.1.1"),
  checkUpdate: () => Promise.resolve(null),
  downloadUpdate: vi.fn(),
  installUpdate: vi.fn(),
  readProjectBytes: vi.fn(),
  exportProjectPdf: vi.fn(),
  exportProjectZip: vi.fn(),
  pickSavePdf: vi.fn(),
  pickSaveZip: vi.fn(),
  newProjectFromPaper: vi.fn(),
  newProjectFromSource: vi.fn(),
  newProjectFromPdf: vi.fn(),
}));

vi.mock("./write/pdfjs", () => ({ loadPdf: vi.fn() }));

const savedShell = () => JSON.parse(localStorage.getItem("paperz.shell") ?? "null");

beforeEach(() => {
  localStorage.clear();
  saved = view;
  vi.mocked(translateSection).mockReset();
  vi.mocked(cancelTranslation).mockReset();
  vi.mocked(saveTranslation).mockReset();
  vi.mocked(reuseDraft).mockReset();
  vi.mocked(dropSetAside).mockReset();
  vi.mocked(approveTerm).mockReset();
  vi.mocked(proposeSectionTerms).mockReset();
  vi.mocked(searchLibrary).mockReset();
  vi.mocked(readProjectFile).mockReset().mockResolvedValue("");
  vi.mocked(writeProjectFile).mockReset().mockResolvedValue();
  asides = [];
  terms = [];
  projects = [];
  tree = [];
});

async function openPaper() {
  render(<App />);
  fireEvent.click(screen.getByRole("button", { name: "Thư viện" }));
  fireEvent.click(await screen.findByText("Attention Is All You Need"));
  await screen.findByText("Recurrent models.");
}

/** A window wide enough for both panes and the panel beside them, before this change. */
function wide() {
  Object.defineProperty(window, "innerWidth", { value: 1300, configurable: true, writable: true });
}

/** The panel starts closed: opens the one with this name from the top bar, unless it is open. */
function openPanel(name: string) {
  if (!screen.queryByRole("complementary", { name })) fireEvent.click(screen.getByRole("button", { name }));
}

/** Write mode on project luan-van with `file` open. */
function writeProject(file: string) {
  localStorage.setItem("paperz.shell", JSON.stringify({ mode: "write", panel: "files" }));
  localStorage.setItem("paperz.project", JSON.stringify({ projectId: "luan-van", file, open: [] }));
}

describe("App", () => {
  it("the Contents panel lists the open paper's sections", async () => {
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: "Thư viện" }));
    fireEvent.click(await screen.findByText("Attention Is All You Need"));
    fireEvent.click(screen.getByRole("button", { name: "Mục lục" }));
    expect(await screen.findByRole("button", { name: "Background" })).toBeTruthy();
    expect(await screen.findByText("Recurrent models.")).toBeTruthy();
  });

  it("keeping a figure label saves it and reads the section again", async () => {
    const figure = (text: string, origin: "human" | "machine"): SectionView => ({
      ...view,
      blocks: [
        {
          block: {
            type: "figure",
            id: "s1.b1",
            caption: "Loss.",
            labels: [{ id: "s1.b1.l1", text: "Epoch", kind: "tikz" }],
          },
          checks: [],
          labels: [
            {
              id: "s1.b1.l1",
              checks: [],
              translation: { origin, status: "ok", text },
              placement: origin === "human" ? "kept" : "figure",
            },
          ],
        },
      ],
    });
    saved = figure("Số vòng", "machine");
    vi.mocked(keepLabel).mockImplementation(() => {
      saved = figure("Epoch", "human");
      return Promise.resolve();
    });
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: "Thư viện" }));
    fireEvent.click(await screen.findByText("Attention Is All You Need"));
    fireEvent.click(await screen.findByRole("button", { name: "Giữ nguyên" }));
    expect(keepLabel).toHaveBeenCalledWith("d1", "s1.b1.l1", true);
    expect(await screen.findByTitle("Trong PDF dịch, hình giữ chữ gốc")).toBeTruthy();
    expect(screen.queryByText("Số vòng")).toBeNull();
  });

  it("has no rail column", () => {
    render(<App />);
    expect(document.querySelector(".rail")).toBeNull();
  });

  it("Ctrl+B shows and hides the side panel, which starts closed", async () => {
    render(<App />);
    expect(screen.queryByRole("complementary")).toBeNull();
    fireEvent.keyDown(window, { key: "b", ctrlKey: true });
    expect(screen.getByRole("complementary", { name: "Mục lục" })).toBeTruthy();
    expect(savedShell().panelOpen).toBe(true);
    fireEvent.keyDown(window, { key: "b", ctrlKey: true });
    expect(screen.queryByRole("complementary")).toBeNull();
    expect(savedShell().panelOpen).toBe(false);
  });

  it("switching to Viết LaTeX shows Project files and the empty state; back shows Contents", () => {
    render(<App />);
    openPanel("Mục lục");
    fireEvent.click(screen.getByRole("radio", { name: "Viết LaTeX" }));
    expect(screen.getByRole("complementary", { name: "Tệp của dự án" })).toBeTruthy();
    expect(screen.getAllByText("Chưa có dự án LaTeX nào.").length).toBe(2);
    fireEvent.click(screen.getByRole("radio", { name: "Đọc & dịch" }));
    expect(screen.getByRole("complementary", { name: "Mục lục" })).toBeTruthy();
  });

  it("Escape closes Add paper", () => {
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: "Thư viện" }));
    fireEvent.click(screen.getByRole("button", { name: "Thêm paper" }));
    expect(screen.getByRole("heading", { name: "Thêm paper" })).toBeTruthy();
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("heading", { name: "Thêm paper" })).toBeNull();
  });

  it("shows one pane in a narrow window, and the chosen layout again when it widens", async () => {
    const resize = (width: number) =>
      act(() => {
        Object.defineProperty(window, "innerWidth", { value: width, configurable: true, writable: true });
        window.dispatchEvent(new Event("resize"));
      });
    await openPaper();
    expect(savedShell()?.layout ?? "both").toBe("both");
    resize(800);
    fireEvent.click(screen.getByRole("button", { name: "Bố cục" }));
    fireEvent.click(screen.getByRole("menuitemradio", { name: /^Chỉ bản gốc/ }));
    const cols = () => document.querySelector(".sheet")?.getAttribute("style") ?? "";
    expect(cols()).toMatch(/--cols: 1fr \d+px 0/);
    expect(document.querySelector(".sheet.single")).toBeTruthy();
    resize(1300);
    expect(cols()).not.toMatch(/--cols: 1fr \d+px 0/);
    expect(document.querySelector(".sheet.single")).toBeNull();
    expect(savedShell()?.layout ?? "both").toBe("both");
  });

  it("lays the panel over the panes in a wide window, closing it after a pick", async () => {
    wide();
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: "Thư viện" }));
    const panel = screen.getByRole("complementary", { name: "Thư viện" });
    expect(panel.className).toContain("overlay");
    fireEvent.click(await screen.findByText("Attention Is All You Need"));
    await waitFor(() => expect(screen.queryByRole("complementary")).toBeNull());
    fireEvent.click(screen.getByRole("button", { name: "Thư viện" }));
    fireEvent.keyDown(document.body, { key: "Escape" });
    expect(screen.queryByRole("complementary")).toBeNull();
  });

  it("closes the panel after an outline heading is picked", async () => {
    wide();
    projects = [thesis];
    tree = [{ path: "main.tex", kind: "file", size: 5 }];
    vi.mocked(readProjectFile).mockResolvedValue("x\n\\section{A}\ny");
    writeProject("main.tex");
    render(<App />);
    openPanel("Tệp của dự án");
    fireEvent.click(await screen.findByRole("button", { name: "A" }));
    await waitFor(() => expect(screen.queryByRole("complementary")).toBeNull());
  });

  it("closes the panel when Add paper opens", () => {
    wide();
    render(<App />);
    openPanel("Thư viện");
    fireEvent.click(screen.getByRole("button", { name: "Thêm paper" }));
    expect(screen.queryByRole("complementary")).toBeNull();
    expect(screen.getByRole("heading", { name: "Thêm paper" })).toBeTruthy();
  });

  it("closes the panel when New project opens", async () => {
    wide();
    render(<App />);
    openPanel("Thư viện");
    fireEvent.click(await screen.findByRole("button", { name: "Dự án mới" }));
    expect(screen.queryByRole("complementary")).toBeNull();
    expect(screen.getByLabelText("Tên dự án")).toBeTruthy();
  });

  it("Escape closes only the panel, then Settings", () => {
    wide();
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: "Cài đặt" }));
    openPanel("Thư viện");
    fireEvent.keyDown(document.body, { key: "Escape" });
    expect(screen.queryByRole("complementary")).toBeNull();
    expect(screen.getByRole("heading", { name: "Cài đặt" })).toBeTruthy();
    fireEvent.keyDown(document.body, { key: "Escape" });
    expect(screen.queryByRole("heading", { name: "Cài đặt" })).toBeNull();
  });

  it("Escape in a field inside the panel does not close it", async () => {
    wide();
    render(<App />);
    openPanel("Thư viện");
    const row = await screen.findByText("Attention Is All You Need");
    fireEvent.doubleClick(row);
    const panel = screen.getByRole("complementary", { name: "Thư viện" });
    const box = within(panel).getByRole("textbox");
    fireEvent.keyDown(box, { key: "Escape" });
    expect(screen.getByRole("complementary", { name: "Thư viện" })).toBeTruthy();
  });

  it("pressing in the top bar keeps the panel open", () => {
    wide();
    render(<App />);
    openPanel("Thư viện");
    fireEvent.pointerDown(screen.getByRole("button", { name: "Bố cục" }));
    fireEvent.click(screen.getByRole("button", { name: "Bố cục" }));
    expect(screen.getByRole("complementary", { name: "Thư viện" })).toBeTruthy();
    expect(
      screen.getByRole("menuitemcheckbox", { name: "Bảng bên" }).getAttribute("aria-checked"),
    ).toBe("true");
    fireEvent.keyDown(document.body, { key: "Escape" });
    fireEvent.pointerDown(screen.getByRole("radio", { name: "Viết LaTeX" }));
    fireEvent.click(screen.getByRole("radio", { name: "Viết LaTeX" }));
    expect(screen.getByRole("complementary", { name: "Thư viện" })).toBeTruthy();
  });

  it("the panel can be resized while over the panes", () => {
    wide();
    render(<App />);
    openPanel("Thư viện");
    const panel = screen.getByRole("complementary", { name: "Thư viện" });
    const edge = within(panel).getByRole("separator", { name: "Đổi độ rộng bảng bên" });
    const before = Number(edge.getAttribute("aria-valuenow"));
    fireEvent.keyDown(edge, { key: "ArrowRight" });
    expect(Number(edge.getAttribute("aria-valuenow"))).toBe(before + 10);
    expect(savedShell().panelWidth).toBe(before + 10);
  });

  it("returns focus to where it was after Escape from Search, whose box takes focus", () => {
    wide();
    render(<App />);
    const field = document.createElement("input");
    document.body.append(field);
    field.focus();
    fireEvent.keyDown(window, { key: "F", code: "KeyF", ctrlKey: true, shiftKey: true });
    expect(document.activeElement).toBe(screen.getByRole("searchbox"));
    fireEvent.keyDown(document.activeElement as Element, { key: "Escape" });
    expect(screen.queryByRole("complementary")).toBeNull();
    expect(document.activeElement).toBe(field);
    field.remove();
  });

  it("returns focus to where it was when Ctrl+B closes the panel", () => {
    wide();
    render(<App />);
    const field = document.createElement("input");
    document.body.append(field);
    field.focus();
    fireEvent.keyDown(window, { key: "b", ctrlKey: true });
    expect(document.activeElement).not.toBe(field);
    fireEvent.keyDown(window, { key: "b", ctrlKey: true });
    expect(screen.queryByRole("complementary")).toBeNull();
    expect(document.activeElement).toBe(field);
    field.remove();
  });

  it("returns focus to where it was after Escape", () => {
    wide();
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: "Cài đặt" }));
    const field = document.createElement("input");
    document.body.append(field);
    field.focus();
    fireEvent.keyDown(window, { key: "b", ctrlKey: true });
    expect(document.activeElement).not.toBe(field);
    fireEvent.keyDown(document.body, { key: "Escape" });
    expect(document.activeElement).toBe(field);
    field.remove();
  });

  it("keeps the medium overlay open when a double-click on a row starts a rename", async () => {
    Object.defineProperty(window, "innerWidth", { value: 1000, configurable: true, writable: true });
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: "Thư viện" }));
    const row = await screen.findByText("Attention Is All You Need");
    fireEvent.click(row);
    fireEvent.click(row);
    fireEvent.doubleClick(row);
    await act(() => new Promise((done) => setTimeout(done, 400)));
    const panel = screen.getByRole("complementary", { name: "Thư viện" });
    expect(within(panel).getByRole("textbox")).toBeTruthy();
  });

  it("Escape with the Layout menu open closes only the menu", () => {
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: "Thư viện" }));
    fireEvent.click(screen.getByRole("button", { name: "Thêm paper" }));
    fireEvent.click(screen.getByRole("button", { name: "Bố cục" }));
    expect(screen.getByRole("menu")).toBeTruthy();
    fireEvent.keyDown(document, { key: "Escape" });
    expect(screen.queryByRole("menu")).toBeNull();
    expect(screen.getByRole("heading", { name: "Thêm paper" })).toBeTruthy();
  });

  it("a corrupted paperz.shell still renders the library", async () => {
    localStorage.setItem("paperz.shell", "{oops");
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: "Thư viện" }));
    expect(await screen.findByText("Attention Is All You Need")).toBeTruthy();
  });

  it("translates the open section, filling rows in as blocks finish", async () => {
    let emit: (e: TranslateEvent) => void = () => {};
    let done: () => void = () => {};
    vi.mocked(translateSection).mockImplementation((_doc, _section, _mode, _options, onEvent) => {
      emit = onEvent;
      return new Promise((resolve) => {
        done = () => resolve([]);
      });
    });
    await openPaper();
    fireEvent.click(screen.getByRole("button", { name: "Dịch mục này" }));
    expect(translateSection).toHaveBeenCalledWith(
      "d1",
      "s1",
      "careful",
      { retranslate: false, overwriteHuman: false },
      expect.any(Function),
    );
    expect(screen.getByRole("button", { name: "Dừng" })).toBeTruthy();
    act(() => emit({ event: "section_started", total: 2 }));
    expect(await screen.findByText("Đang dịch 0/2")).toBeTruthy();
    saved = {
      ...view,
      blocks: [
        {
          block: { type: "paragraph", id: "s1.b1", text: "Recurrent models." },
          checks: [],
          translation: { origin: "machine", status: "ok", text: "Các mô hình hồi quy." },
        },
      ],
    };
    act(() =>
      emit({
        event: "block_finished",
        index: 0,
        report: {
          block_id: "s1.b1",
          result: { result: "translated", status: "ok", from_cache: false, attempts: 1, issues: [] },
        },
      }),
    );
    expect(await screen.findByText("Các mô hình hồi quy.")).toBeTruthy();
    expect(screen.getByText("Đang dịch 1/2")).toBeTruthy();
    await act(async () => done());
    expect(screen.queryByRole("progressbar")).toBeNull();
    expect(screen.getByRole("button", { name: "Dịch mục này" })).toBeTruthy();
  });

  it("says what to set when no model is chosen", async () => {
    vi.mocked(translateSection).mockRejectedValue("model_not_set:careful");
    await openPaper();
    fireEvent.click(screen.getByRole("button", { name: "Dịch mục này" }));
    expect(await screen.findByText(/Chưa chọn model dịch/)).toBeTruthy();
    expect(translateSection).toHaveBeenCalledWith(
      "d1",
      "s1",
      "careful",
      { retranslate: false, overwriteHuman: false },
      expect.any(Function),
    );
  });

  it("says so when the model keeps a block waiting", async () => {
    let done: () => void = () => {};
    vi.mocked(translateSection).mockImplementation(
      () => new Promise((resolve) => (done = () => resolve([]))),
    );
    await openPaper();
    vi.useFakeTimers();
    try {
      fireEvent.click(screen.getByRole("button", { name: "Dịch mục này" }));
      act(() => void vi.advanceTimersByTime(59_000));
      expect(screen.queryByText(/chưa trả lời hơn 1 phút/)).toBeNull();
      act(() => void vi.advanceTimersByTime(2_000));
      expect(screen.getByText(/chưa trả lời hơn 1 phút/)).toBeTruthy();
      await act(async () => done());
      expect(screen.queryByText(/chưa trả lời hơn 1 phút/)).toBeNull();
    } finally {
      vi.useRealTimers();
    }
  });

  it("Stop ends the run as stopped, without an error", async () => {
    let reject: (e: unknown) => void = () => {};
    vi.mocked(translateSection).mockImplementation(
      () =>
        new Promise((_, r) => {
          reject = r;
        }),
    );
    vi.mocked(cancelTranslation).mockImplementation(() => {
      reject("cancelled");
      return Promise.resolve();
    });
    await openPaper();
    fireEvent.click(screen.getByRole("button", { name: "Dịch mục này" }));
    fireEvent.click(screen.getByRole("button", { name: "Dừng" }));
    expect(cancelTranslation).toHaveBeenCalledTimes(1);
    expect(await screen.findByText("Đã dừng ở 0/0")).toBeTruthy();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("translates the section again at once when you edited nothing", async () => {
    vi.mocked(translateSection).mockResolvedValue([]);
    await openPaper();
    fireEvent.click(screen.getByRole("button", { name: "Thêm cách dịch" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Dịch lại cả mục" }));
    expect(translateSection).toHaveBeenCalledWith(
      "d1",
      "s1",
      "careful",
      { retranslate: true, overwriteHuman: false },
      expect.any(Function),
    );
  });

  it("asks before replacing translations you edited", async () => {
    vi.mocked(translateSection).mockResolvedValue([]);
    saved = {
      ...view,
      blocks: [
        {
          block: { type: "paragraph", id: "s1.b1", text: "Recurrent models." },
          checks: [],
          translation: { origin: "human", status: "ok", text: "Mô hình hồi quy của tôi." },
        },
      ],
    };
    await openPaper();
    const again = () => {
      fireEvent.click(screen.getByRole("button", { name: "Thêm cách dịch" }));
      fireEvent.click(screen.getByRole("menuitem", { name: "Dịch lại cả mục" }));
    };
    again();
    expect(translateSection).not.toHaveBeenCalled();
    expect(screen.getByText(/1 đoạn bạn đã sửa/)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Huỷ" }));
    expect(screen.queryByText(/1 đoạn bạn đã sửa/)).toBeNull();
    expect(translateSection).not.toHaveBeenCalled();

    again();
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByText(/1 đoạn bạn đã sửa/)).toBeNull();

    again();
    fireEvent.click(screen.getByRole("button", { name: "Thay cả bản bạn sửa" }));
    expect(translateSection).toHaveBeenLastCalledWith(
      "d1",
      "s1",
      "careful",
      { retranslate: true, overwriteHuman: true },
      expect.any(Function),
    );
    await act(async () => {});

    again();
    fireEvent.click(screen.getByRole("button", { name: "Giữ bản bạn sửa" }));
    expect(translateSection).toHaveBeenLastCalledWith(
      "d1",
      "s1",
      "careful",
      { retranslate: true, overwriteHuman: false },
      expect.any(Function),
    );
  });

  it("Ctrl+P is caught before the editor and opens quick open; again closes it", () => {
    render(<App />);
    const inside = screen.getByRole("button", { name: "Cài đặt" });
    const notPrevented = fireEvent.keyDown(inside, { key: "p", ctrlKey: true });
    expect(notPrevented).toBe(false);
    expect(screen.getByRole("combobox", { name: "Mở nhanh" })).toBeTruthy();
    fireEvent.keyDown(window, { key: "P", ctrlKey: true });
    expect(screen.queryByRole("combobox", { name: "Mở nhanh" })).toBeNull();
  });

  it("quick open goes to a paper, then a project at its main file, then back to the paper", async () => {
    projects = [thesis];
    tree = [{ path: "main.tex", kind: "file", size: 5 }];
    render(<App />);
    await screen.findByRole("button", { name: "Thư viện" });
    fireEvent.keyDown(window, { key: "p", ctrlKey: true });
    const box = () => screen.getByRole("combobox", { name: "Mở nhanh" });
    fireEvent.change(box(), { target: { value: "attention" } });
    await screen.findByRole("option", { name: /Attention Is All You Need/ });
    fireEvent.keyDown(box(), { key: "Enter" });
    expect(await screen.findByText("Recurrent models.")).toBeTruthy();

    fireEvent.keyDown(window, { key: "p", ctrlKey: true });
    fireEvent.change(box(), { target: { value: "luan" } });
    await screen.findByRole("option", { name: /Luận văn/ });
    fireEvent.keyDown(box(), { key: "Enter" });
    await waitFor(() => expect(readProjectFile).toHaveBeenCalledWith("luan-van", "main.tex"));
    expect(savedShell().mode).toBe("write");

    fireEvent.keyDown(window, { key: "p", ctrlKey: true });
    const list = await screen.findByRole("listbox", { name: "Mở nhanh" });
    const first = (await within(list).findAllByRole("option"))[0];
    expect(first?.textContent).toContain("Attention Is All You Need");
    fireEvent.keyDown(box(), { key: "Enter" });
    await waitFor(() => expect(savedShell().mode).toBe("read"));
  });

  it("while an image is previewed, Ctrl+P then Enter goes back to the file being written", async () => {
    projects = [thesis];
    tree = [
      { path: "main.tex", kind: "file", size: 5 },
      { path: "fig.png", kind: "file", size: 5 },
    ];
    vi.mocked(readProjectBytes).mockResolvedValue(new Uint8Array());
    const urls = { create: URL.createObjectURL, revoke: URL.revokeObjectURL };
    URL.createObjectURL = () => "blob:fig";
    URL.revokeObjectURL = () => {};
    onTestFinished(() => {
      URL.createObjectURL = urls.create;
      URL.revokeObjectURL = urls.revoke;
    });
    render(<App />);
    fireEvent.click(screen.getByRole("radio", { name: "Viết LaTeX" }));
    const box = () => screen.getByRole("combobox", { name: "Mở nhanh" });
    const pick = async (query: string, name: RegExp) => {
      fireEvent.keyDown(window, { key: "p", ctrlKey: true });
      fireEvent.change(box(), { target: { value: query } });
      await screen.findByRole("option", { name });
      fireEvent.keyDown(box(), { key: "Enter" });
    };
    await pick("luan", /Luận văn/);
    await waitFor(() => expect(readProjectFile).toHaveBeenCalledWith("luan-van", "main.tex"));
    await pick("fig", /fig\.png/);
    fireEvent.keyDown(window, { key: "p", ctrlKey: true });
    const list = await screen.findByRole("listbox", { name: "Mở nhanh" });
    const first = (await within(list).findAllByRole("option"))[0];
    expect(first?.textContent).toContain("main.tex");
  });

  it("Ctrl+P works on any keyboard layout, by the key's place", () => {
    render(<App />);
    fireEvent.keyDown(window, { key: "з", code: "KeyP", ctrlKey: true });
    expect(screen.getByRole("combobox", { name: "Mở nhanh" })).toBeTruthy();
  });

  it("opening a file in a folder from quick open shows that folder open in Files", async () => {
    projects = [thesis];
    tree = [
      { path: "main.tex", kind: "file", size: 5 },
      { path: "sec", kind: "dir", size: 0 },
      { path: "sec/intro.tex", kind: "file", size: 5 },
    ];
    localStorage.setItem("paperz.shell", JSON.stringify({ mode: "write", panel: "files", panelOpen: true }));
    localStorage.setItem(
      "paperz.project",
      JSON.stringify({ projectId: "luan-van", file: "main.tex", open: [] }),
    );
    render(<App />);
    openPanel("Tệp của dự án");
    await screen.findByRole("button", { name: "main.tex" });
    fireEvent.keyDown(window, { key: "p", ctrlKey: true });
    const box = screen.getByRole("combobox", { name: "Mở nhanh" });
    fireEvent.change(box, { target: { value: "intro" } });
    await screen.findByRole("option", { name: /intro\.tex/ });
    fireEvent.keyDown(box, { key: "Enter" });
    await waitFor(() => expect(readProjectFile).toHaveBeenCalledWith("luan-van", "sec/intro.tex"));
    expect(JSON.parse(localStorage.getItem("paperz.project") ?? "{}").open).toContain("sec");
  });

  it("marks the outline heading the editor's cursor is under", async () => {
    projects = [thesis];
    tree = [{ path: "main.tex", kind: "file", size: 5 }];
    vi.mocked(readProjectFile).mockResolvedValue("x\n\\section{A}\ny\n\\section{B}\nz");
    localStorage.setItem("paperz.shell", JSON.stringify({ mode: "write", panel: "files", panelOpen: true }));
    localStorage.setItem(
      "paperz.project",
      JSON.stringify({ projectId: "luan-van", file: "main.tex", open: [] }),
    );
    render(<App />);
    openPanel("Tệp của dự án");
    const b = await screen.findByRole("button", { name: "B" });
    expect(b.getAttribute("aria-current")).toBeNull();
    await vi.waitFor(() => expect(document.querySelector(".cm-content")).not.toBeNull());
    fireEvent.click(b);
    await waitFor(() => expect(b.getAttribute("aria-current")).toBe("location"));
    const view = EditorView.findFromDOM(document.querySelector(".cm-content") as HTMLElement);
    act(() => view?.dispatch({ selection: { anchor: view.state.doc.line(3).from } }));
    expect(screen.getByRole("button", { name: "A" }).getAttribute("aria-current")).toBe("location");
    expect(b.getAttribute("aria-current")).toBeNull();
  });

  it("a heading of a pair's translation moves the original only while it is shown", async () => {
    projects = [{ ...thesis, original_pdf: "disk", disk_original: { tex: "D:\\work\\EN\\main.tex" } }];
    tree = [{ path: "main.tex", kind: "file", size: 5 }];
    vi.mocked(readProjectFile).mockResolvedValue("\\section{Một}\n\\section{Hai}\n\\section{Ba}");
    vi.mocked(readOriginalTex).mockReset().mockResolvedValue("x\n\\section{One}\n\\section{Two}");
    vi.mocked(syncProjectOriginal).mockReset().mockResolvedValue(null);
    vi.mocked(projectOriginal).mockReset().mockResolvedValue(new Uint8Array([1]));
    vi.mocked(loadPdf).mockResolvedValue({
      pageCount: 0,
      page: () => Promise.reject(new Error("no pages")),
      outline: () => Promise.resolve([]),
      resolve: () => Promise.resolve(null),
      destroy: () => {},
    });
    localStorage.setItem("paperz.shell", JSON.stringify({ mode: "write", panel: "files", panelOpen: true }));
    localStorage.setItem(
      "paperz.project",
      JSON.stringify({ projectId: "luan-van", file: "main.tex", open: [] }),
    );
    render(<App />);
    openPanel("Tệp của dự án");
    fireEvent.click(await screen.findByRole("button", { name: "Hai" }));
    expect(readOriginalTex).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("radio", { name: "Bản gốc" }));
    fireEvent.click(screen.getByRole("button", { name: "Hai" }));
    // No bookmarks: the place of the heading's line in the original, which is not known either.
    await waitFor(() => expect(syncProjectOriginal).toHaveBeenCalledWith("luan-van", 3));
    expect(await screen.findByText("Không tìm thấy mục này trong bản gốc.")).toBeTruthy();
    // A heading the original does not have.
    vi.mocked(syncProjectOriginal).mockClear();
    fireEvent.click(screen.getByRole("button", { name: "Ba" }));
    expect(await screen.findByText("Không tìm thấy mục này trong bản gốc.")).toBeTruthy();
    expect(syncProjectOriginal).not.toHaveBeenCalled();
  });

  it("a heading without a bookmark or a SyncTeX place moves the original to the heading before it", async () => {
    projects = [{ ...thesis, original_pdf: "disk", disk_original: { tex: "D:\\work\\EN\\main.tex" } }];
    tree = [{ path: "main.tex", kind: "file", size: 5 }];
    vi.mocked(readProjectFile).mockResolvedValue("\\section{Một}\n\\subsection*{Bài tập}");
    vi.mocked(readOriginalTex).mockReset().mockResolvedValue("\\section{One}\n\\subsection*{Exercises}");
    vi.mocked(syncProjectOriginal).mockReset().mockResolvedValue(null);
    vi.mocked(projectOriginal).mockReset().mockResolvedValue(new Uint8Array([1]));
    const resolve = vi.fn(() => Promise.resolve(null));
    vi.mocked(loadPdf).mockResolvedValue({
      pageCount: 0,
      page: () => Promise.reject(new Error("no pages")),
      outline: () => Promise.resolve([{ title: "One", dest: "one", items: [] }]),
      resolve,
      destroy: () => {},
    });
    localStorage.setItem("paperz.pdfView", JSON.stringify({ "luan-van": "original" }));
    localStorage.setItem("paperz.shell", JSON.stringify({ mode: "write", panel: "files", panelOpen: true }));
    localStorage.setItem(
      "paperz.project",
      JSON.stringify({ projectId: "luan-van", file: "main.tex", open: [] }),
    );
    render(<App />);
    openPanel("Tệp của dự án");
    await waitFor(() => expect(projectOriginal).toHaveBeenCalled());
    fireEvent.click(await screen.findByRole("button", { name: "Bài tập" }));
    await waitFor(() => expect(syncProjectOriginal).toHaveBeenCalledWith("luan-van", 2));
    await waitFor(() => expect(resolve).toHaveBeenCalledWith("one"));
    expect(screen.queryByText("Không tìm thấy mục này trong bản gốc.")).toBeNull();
  });

  it("opens a file of the original read-only", async () => {
    projects = [{ ...thesis, original_pdf: "disk", disk_original: { tex: "D:\\work\\x_en.tex" } }];
    tree = [
      { path: "x_en.tex", kind: "file", size: 5, read_only: true },
      { path: "main.tex", kind: "file", size: 5 },
    ];
    vi.mocked(readProjectFile).mockResolvedValue("\\section{One}");
    localStorage.setItem("paperz.shell", JSON.stringify({ mode: "write", panel: "files", panelOpen: true }));
    localStorage.setItem(
      "paperz.project",
      JSON.stringify({ projectId: "luan-van", file: "x_en.tex", open: [] }),
    );
    render(<App />);
    openPanel("Tệp của dự án");
    await vi.waitFor(() =>
      expect(document.querySelector(".cm-content")?.getAttribute("aria-readonly")).toBe("true"),
    );
    expect(screen.getByText("Tệp của bản gốc: chỉ đọc, không sửa được.")).toBeTruthy();
  });

  it("keeps the original's file read-only while the tree loads, first and again", async () => {
    projects = [
      { ...thesis, folder: "D:\\work", original_pdf: "disk", disk_original: { tex: "D:\\work\\x_en.tex" } },
    ];
    tree = [
      { path: "x_en.tex", kind: "file", size: 5, read_only: true },
      { path: "main.tex", kind: "file", size: 5 },
    ];
    // The first tree comes late: the file is already known as the original's.
    let firstTree: (t: FileEntry[]) => void = () => {};
    vi.mocked(projectTree).mockImplementationOnce(
      () => new Promise<FileEntry[]>((resolve) => (firstTree = resolve)),
    );
    onTestFinished(() => void vi.mocked(projectTree).mockImplementation(() => Promise.resolve(tree)));
    vi.mocked(readProjectFile).mockResolvedValue("\\section{One}");
    vi.mocked(createProjectDir).mockResolvedValue(undefined);
    localStorage.setItem("paperz.shell", JSON.stringify({ mode: "write", panel: "files", panelOpen: true }));
    localStorage.setItem(
      "paperz.project",
      JSON.stringify({ projectId: "luan-van", file: "x_en.tex", open: [] }),
    );
    render(<App />);
    openPanel("Tệp của dự án");
    const content = () => document.querySelector(".cm-content");
    await vi.waitFor(() => expect(content()?.getAttribute("aria-readonly")).toBe("true"));
    const editor = content();
    await act(async () => firstTree(tree));
    expect(content()).toBe(editor);

    // A reload of the tree (a new folder) keeps the same read-only editor.
    vi.mocked(projectTree).mockImplementation(() => new Promise<FileEntry[]>(() => {}));
    fireEvent.click(screen.getByRole("button", { name: "Thư mục mới" }));
    const name = screen.getByRole("textbox", { name: "Tên thư mục mới" });
    fireEvent.change(name, { target: { value: "notes" } });
    fireEvent.keyDown(name, { key: "Enter" });
    await waitFor(() => expect(createProjectDir).toHaveBeenCalledWith("luan-van", "notes"));
    await act(() => Promise.resolve());
    expect(content()).toBe(editor);
    expect(editor?.getAttribute("aria-readonly")).toBe("true");
  });

  it("a heading of a chapter file does not move the original: only the main file's do", async () => {
    projects = [{ ...thesis, original_pdf: "disk", disk_original: { tex: "D:\\work\\EN\\main.tex" } }];
    tree = [{ path: "ch.tex", kind: "file", size: 5 }];
    vi.mocked(readProjectFile).mockResolvedValue("\\section{Một}");
    vi.mocked(readOriginalTex).mockReset().mockResolvedValue("\\section{One}");
    vi.mocked(projectOriginal).mockReset().mockRejectedValue("paper_missing");
    localStorage.setItem("paperz.pdfView", JSON.stringify({ "luan-van": "original" }));
    localStorage.setItem("paperz.shell", JSON.stringify({ mode: "write", panel: "files", panelOpen: true }));
    localStorage.setItem(
      "paperz.project",
      JSON.stringify({ projectId: "luan-van", file: "ch.tex", open: [] }),
    );
    render(<App />);
    openPanel("Tệp của dự án");
    await waitFor(() => expect(projectOriginal).toHaveBeenCalled()); // the original is on screen
    fireEvent.click(await screen.findByRole("button", { name: "Một" }));
    expect(await screen.findByText("Không tìm thấy mục này trong bản gốc.")).toBeTruthy();
    expect(readOriginalTex).not.toHaveBeenCalled();
  });

  it("forgets recent files of a project that is gone", async () => {
    projects = [thesis];
    localStorage.setItem(
      "paperz.recent",
      JSON.stringify([{ kind: "file", id: "x.tex", projectId: "gone" }]),
    );
    await openPaper();
    await waitFor(() =>
      expect(JSON.parse(localStorage.getItem("paperz.recent") ?? "[]")).toEqual([
        { kind: "paper", id: "d1" },
      ]),
    );
  });

  it("an answer for a project opened earlier does not pull you back from where you went since", async () => {
    const other: ProjectMeta = { ...thesis, id: "other", name: "Other" };
    projects = [thesis, other];
    localStorage.setItem(
      "paperz.recent",
      JSON.stringify([{ kind: "file", id: "notes.tex", projectId: "other" }]),
    );
    const answers: ((t: FileEntry[]) => void)[] = [];
    vi.mocked(projectTree).mockImplementation((id) =>
      id === "other"
        ? new Promise<FileEntry[]>((resolve) => void answers.push(resolve))
        : Promise.resolve(tree),
    );
    onTestFinished(() => void vi.mocked(projectTree).mockImplementation(() => Promise.resolve(tree)));
    render(<App />);
    await screen.findByRole("button", { name: "Thư viện" });
    const box = () => screen.getByRole("combobox", { name: "Mở nhanh" });
    fireEvent.keyDown(window, { key: "p", ctrlKey: true });
    fireEvent.change(box(), { target: { value: "other" } });
    await screen.findByRole("option", { name: /Other/ });
    fireEvent.keyDown(box(), { key: "Enter" });
    fireEvent.keyDown(window, { key: "p", ctrlKey: true });
    fireEvent.change(box(), { target: { value: "attention" } });
    await screen.findByRole("option", { name: /Attention Is All You Need/ });
    fireEvent.keyDown(box(), { key: "Enter" });
    expect(await screen.findByText("Recurrent models.")).toBeTruthy();
    await act(async () => answers.forEach((answer) => answer([{ path: "notes.tex", kind: "file", size: 1 }])));
    expect(savedShell().mode).toBe("read");
    expect(readProjectFile).not.toHaveBeenCalledWith("other", "notes.tex");
  });

  it("a picture of another project is not shown when saving the open file fails", async () => {
    const other: ProjectMeta = { ...thesis, id: "other", name: "Other" };
    projects = [thesis, other];
    tree = [{ path: "main.tex", kind: "file", size: 5 }];
    vi.mocked(readProjectFile).mockResolvedValue("\\section{A}");
    vi.mocked(writeProjectFile).mockRejectedValue(new Error("disk full"));
    vi.mocked(readProjectBytes).mockReset().mockResolvedValue(new Uint8Array());
    vi.mocked(projectTree).mockImplementation((id) =>
      Promise.resolve(id === "other" ? [{ path: "fig.png", kind: "file", size: 1 }] : tree),
    );
    onTestFinished(() => void vi.mocked(projectTree).mockImplementation(() => Promise.resolve(tree)));
    localStorage.setItem(
      "paperz.recent",
      JSON.stringify([{ kind: "file", id: "fig.png", projectId: "other" }]),
    );
    localStorage.setItem("paperz.shell", JSON.stringify({ mode: "write", panel: "files", panelOpen: true }));
    localStorage.setItem(
      "paperz.project",
      JSON.stringify({ projectId: "luan-van", file: "main.tex", open: [] }),
    );
    render(<App />);
    openPanel("Tệp của dự án");
    const content = await vi.waitFor(() => {
      const el = document.querySelector(".cm-content");
      if (!el) throw new Error("no editor");
      return el as HTMLElement;
    });
    await waitFor(() => expect(content.textContent).toContain("section"));
    const view = EditorView.findFromDOM(content);
    act(() => view?.dispatch({ changes: { from: view.state.doc.length, insert: " B" } }));
    fireEvent.keyDown(window, { key: "p", ctrlKey: true });
    const box = screen.getByRole("combobox", { name: "Mở nhanh" });
    fireEvent.change(box, { target: { value: "fig" } });
    await screen.findByRole("option", { name: /fig\.png/ });
    fireEvent.keyDown(box, { key: "Enter" });
    await waitFor(() => expect(writeProjectFile).toHaveBeenCalled());
    await act(async () => {});
    expect(readProjectBytes).not.toHaveBeenCalled();
    expect(JSON.parse(localStorage.getItem("paperz.recent") ?? "[]")[0]).not.toEqual({
      kind: "file",
      id: "fig.png",
      projectId: "other",
    });
  });

  it("Escape in quick open leaves Settings open", () => {
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: "Cài đặt" }));
    fireEvent.keyDown(window, { key: "p", ctrlKey: true });
    fireEvent.keyDown(screen.getByRole("combobox", { name: "Mở nhanh" }), { key: "Escape" });
    expect(screen.queryByRole("combobox", { name: "Mở nhanh" })).toBeNull();
    expect(screen.getByRole("heading", { name: "Cài đặt" })).toBeTruthy();
  });

  it("the rail's Settings button opens Settings; Escape closes it", async () => {
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: "Cài đặt" }));
    expect(screen.getByRole("heading", { name: "Cài đặt" })).toBeTruthy();
    expect(await screen.findByRole("group", { name: "Model" })).toBeTruthy();
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("heading", { name: "Cài đặt" })).toBeNull();
  });

  it("a missing model opens Settings from the message, and the reader comes back after", async () => {
    vi.mocked(translateSection).mockRejectedValue("model_not_set:careful");
    await openPaper();
    fireEvent.click(screen.getByRole("button", { name: "Dịch mục này" }));
    fireEvent.click(await screen.findByRole("button", { name: "Mở Cài đặt" }));
    expect(screen.getByRole("heading", { name: "Cài đặt" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Cài đặt" }));
    expect(screen.queryByRole("heading", { name: "Cài đặt" })).toBeNull();
    expect(await screen.findByText("Recurrent models.")).toBeTruthy();
  });

  describe("editing a translation", () => {
    const machine: SectionView = {
      ...view,
      blocks: [
        {
          block: { type: "paragraph", id: "s1.b1", text: "Recurrent models." },
          checks: [],
          translation: { origin: "machine", status: "ok", text: "Mô hình hồi quy." },
        },
      ],
    };
    const human = (text: string): SectionView => ({
      ...view,
      blocks: [
        {
          block: { type: "paragraph", id: "s1.b1", text: "Recurrent models." },
          checks: [],
          translation: { origin: "human", status: "ok", text },
        },
      ],
    });
    const translationCell = () =>
      document.querySelector('[data-block="s1.b1"] .cell.translation') as HTMLElement;

    it("double-click edits in place; Lưu saves and shows your translation", async () => {
      saved = machine;
      vi.mocked(saveTranslation).mockImplementation(() => {
        saved = human("Mô hình hồi quy.");
        return Promise.resolve({ outcome: "saved" });
      });
      await openPaper();
      await screen.findByText("Mô hình hồi quy.");
      fireEvent.doubleClick(translationCell());
      fireEvent.click(await screen.findByRole("button", { name: "Lưu" }));
      expect(saveTranslation).toHaveBeenCalledWith("d1", "s1.b1", "Mô hình hồi quy.", {
        replaces: null,
        fromSetAside: null,
      });
      await vi.waitFor(() => expect(document.querySelector(".block-editor")).toBeNull());
      await vi.waitFor(() =>
        expect(translationCell().querySelector(".mark.dot")).not.toBeNull(),
      );
    });

    it("asks before replacing your translation changed meanwhile", async () => {
      saved = human("Của tôi.");
      vi.mocked(saveTranslation)
        .mockResolvedValueOnce({ outcome: "kept_human", current: "Đổi ở chỗ khác." })
        .mockResolvedValueOnce({ outcome: "saved" });
      await openPaper();
      await screen.findByText("Của tôi.");
      fireEvent.doubleClick(translationCell());
      fireEvent.click(await screen.findByRole("button", { name: "Lưu" }));
      expect(saveTranslation).toHaveBeenLastCalledWith("d1", "s1.b1", "Của tôi.", {
        replaces: "Của tôi.",
        fromSetAside: null,
      });
      const bar = await screen.findByRole("group", { name: "Thay bản dịch" });
      fireEvent.click(within(bar).getByRole("button", { name: "Thay" }));
      expect(saveTranslation).toHaveBeenLastCalledWith("d1", "s1.b1", "Của tôi.", {
        replaces: "Đổi ở chỗ khác.",
        fromSetAside: null,
      });
      await vi.waitFor(() => expect(document.querySelector(".block-editor")).toBeNull());
    });

    it("Escape in the editor closes only the editor", async () => {
      saved = machine;
      await openPaper();
      await screen.findByText("Mô hình hồi quy.");
      fireEvent.doubleClick(translationCell());
      const editor = await vi.waitFor(() => {
        const el = document.querySelector(".ProseMirror");
        if (!el) throw new Error("no editor");
        return el;
      });
      fireEvent.keyDown(editor, { key: "Escape" });
      expect(document.querySelector(".block-editor")).toBeNull();
      expect(screen.getByText("Recurrent models.")).toBeTruthy();
      expect(saveTranslation).not.toHaveBeenCalled();
    });
  });

  describe("set-aside translations", () => {
    const openAsides = async () => {
      await openPaper();
      fireEvent.click(await screen.findByRole("button", { name: "Bản dịch bị gác lại (1)" }));
    };
    const row = () => document.querySelector('[data-block="s1.b1"]') as HTMLElement;

    it("Bỏ drops it and the badge goes", async () => {
      asides = [oldOne];
      vi.mocked(dropSetAside).mockImplementation(() => {
        asides = [];
        return Promise.resolve();
      });
      await openAsides();
      fireEvent.click(await screen.findByRole("button", { name: "Bỏ" }));
      expect(dropSetAside).toHaveBeenCalledWith("d1", 5);
      expect(await screen.findByText("Không còn bản dịch nào bị gác lại.")).toBeTruthy();
      expect(screen.getByRole("button", { name: "Bản dịch bị gác lại" })).toBeTruthy();
    });

    it("Dùng lại: pick a block, finish the draft, save it from the set-aside entry", async () => {
      asides = [oldOne];
      vi.mocked(reuseDraft).mockResolvedValue("Mô hình hồi quy cũ.");
      vi.mocked(saveTranslation).mockResolvedValue({ outcome: "saved" });
      await openAsides();
      fireEvent.click(await screen.findByRole("button", { name: "Dùng lại" }));
      expect(screen.getByText("Chọn khối để đặt bản dịch này vào.")).toBeTruthy();
      fireEvent.click(row());
      expect(reuseDraft).toHaveBeenCalledWith("d1", 5, "s1.b1");
      fireEvent.click(await screen.findByRole("button", { name: "Lưu" }));
      expect(saveTranslation).toHaveBeenCalledWith("d1", "s1.b1", "Mô hình hồi quy cũ.", {
        replaces: null,
        fromSetAside: 5,
      });
      expect(screen.queryByText("Chọn khối để đặt bản dịch này vào.")).toBeNull();
    });

    it("Dùng lại closes the panel, so the text to pick from is not covered", async () => {
      asides = [oldOne];
      await openAsides();
      fireEvent.click(await screen.findByRole("button", { name: "Dùng lại" }));
      expect(screen.queryByRole("complementary")).toBeNull();
      expect(screen.getByText("Chọn khối để đặt bản dịch này vào.")).toBeTruthy();
    });

    it("asks before putting it on a block holding your translation", async () => {
      asides = [oldOne];
      saved = {
        ...view,
        blocks: [
          {
            block: { type: "paragraph", id: "s1.b1", text: "Recurrent models." },
            checks: [],
            translation: { origin: "human", status: "ok", text: "Của tôi." },
          },
        ],
      };
      vi.mocked(reuseDraft).mockResolvedValue("Cũ.");
      vi.mocked(saveTranslation).mockResolvedValue({ outcome: "saved" });
      await openAsides();
      await screen.findByText("Của tôi.");
      fireEvent.click(await screen.findByRole("button", { name: "Dùng lại" }));
      fireEvent.click(row());
      const bar = await screen.findByRole("group", { name: "Thay bản dịch" });
      fireEvent.click(within(bar).getByRole("button", { name: "Huỷ" }));
      expect(reuseDraft).not.toHaveBeenCalled();
      expect(screen.queryByRole("group", { name: "Thay bản dịch" })).toBeNull();

      fireEvent.click(row());
      fireEvent.click(
        within(await screen.findByRole("group", { name: "Thay bản dịch" })).getByRole("button", {
          name: "Thay",
        }),
      );
      expect(reuseDraft).toHaveBeenCalledWith("d1", 5, "s1.b1");
      fireEvent.click(await screen.findByRole("button", { name: "Lưu" }));
      expect(saveTranslation).toHaveBeenCalledWith("d1", "s1.b1", "Cũ.", {
        replaces: "Của tôi.",
        fromSetAside: 5,
      });
    });

    it("Escape leaves pick mode", async () => {
      asides = [oldOne];
      await openAsides();
      fireEvent.click(await screen.findByRole("button", { name: "Dùng lại" }));
      fireEvent.keyDown(window, { key: "Escape" });
      expect(screen.queryByText("Chọn khối để đặt bản dịch này vào.")).toBeNull();
      fireEvent.click(row());
      expect(reuseDraft).not.toHaveBeenCalled();
    });
  });

  describe("glossary", () => {
    const openGlossary = async (count: number) => {
      await openPaper();
      fireEvent.click(await screen.findByRole("button", { name: `Thuật ngữ (${count})` }));
    };

    it("the rail counts pending terms; a refused approve shows on the term", async () => {
      terms = [pendingTerm(2, "dropout")];
      vi.mocked(approveTerm).mockRejectedValue("already_approved");
      await openGlossary(1);
      expect(screen.getByText("1 chờ duyệt")).toBeTruthy();
      fireEvent.click(await screen.findByRole("button", { name: "Duyệt" }));
      expect(approveTerm).toHaveBeenCalledWith(2);
      expect(await screen.findByText("Đã có bản duyệt cho thuật ngữ này.")).toBeTruthy();
    });

    it("proposes once for the open section, then lists the new terms", async () => {
      let finish = (): void => {};
      vi.mocked(proposeSectionTerms).mockImplementation((_doc, _section, onProgress) => {
        onProgress(0, 1);
        return new Promise((resolve) => {
          finish = () => {
            terms = [pendingTerm(7, "BLEU"), pendingTerm(8, "beam search")];
            resolve({ proposed: terms, parts: 1, failed_parts: 0 });
          };
        });
      });
      terms = [pendingTerm(2, "dropout")];
      await openGlossary(1);
      fireEvent.click(await screen.findByRole("button", { name: "Đề xuất thuật ngữ cho mục này" }));
      const busy = await screen.findByRole("button", { name: "Đang đọc 0/1" });
      fireEvent.click(busy);
      expect(proposeSectionTerms).toHaveBeenCalledTimes(1);
      expect(vi.mocked(proposeSectionTerms).mock.calls[0]?.slice(0, 2)).toEqual(["d1", "s1"]);
      await act(async () => finish());
      expect(await screen.findByText("Đã đề xuất 2 thuật ngữ.")).toBeTruthy();
      expect(await screen.findByText("BLEU")).toBeTruthy();
      expect(screen.getByRole("button", { name: "Thuật ngữ (2)" })).toBeTruthy();
    });

    it("a missing key opens Settings from the message", async () => {
      vi.mocked(proposeSectionTerms).mockRejectedValue("missing_key:openai");
      terms = [pendingTerm(2, "dropout")];
      await openGlossary(1);
      fireEvent.click(await screen.findByRole("button", { name: "Đề xuất thuật ngữ cho mục này" }));
      fireEvent.click(await screen.findByRole("button", { name: "Mở Cài đặt" }));
      expect(await screen.findByRole("heading", { name: "Cài đặt" })).toBeTruthy();
    });
  });

  it("a search hit opens its paper and section in read mode and outlines the block", async () => {
    vi.mocked(searchLibrary).mockResolvedValue({
      total: 1,
      hits: [
        {
          doc_id: "d1",
          title: "Attention Is All You Need",
          section_id: "s1",
          block_id: "s1.b1",
          section_heading: "Introduction",
          snippet: "Recurrent models.",
        },
      ],
    });
    render(<App />);
    fireEvent.click(screen.getByRole("radio", { name: "Viết LaTeX" }));
    fireEvent.click(screen.getByRole("button", { name: "Tìm kiếm" }));
    fireEvent.change(screen.getByRole("searchbox"), { target: { value: "recurrent" } });
    fireEvent.click(
      await screen.findByRole("button", { name: /Attention Is All You Need · Introduction/ }),
    );
    expect(savedShell().mode).toBe("read");
    await screen.findByText("Recurrent models.", { selector: ".cell *" });
    const row = document.querySelector('[data-block="s1.b1"]') as HTMLElement;
    expect(row.classList.contains("on")).toBe(true);
  });

  it("Search shows the same hits after a pick and reopening", async () => {
    vi.mocked(searchLibrary).mockResolvedValue({
      total: 1,
      hits: [
        {
          doc_id: "d1",
          title: "Attention Is All You Need",
          section_id: "s1",
          block_id: "s1.b1",
          section_heading: "Introduction",
          snippet: "Recurrent models.",
        },
      ],
    });
    render(<App />);
    openPanel("Tìm kiếm");
    fireEvent.change(screen.getByRole("searchbox"), { target: { value: "recurrent" } });
    fireEvent.click(
      await screen.findByRole("button", { name: /Attention Is All You Need · Introduction/ }),
    );
    await waitFor(() => expect(screen.queryByRole("complementary")).toBeNull());
    openPanel("Tìm kiếm");
    expect((screen.getByRole("searchbox") as HTMLInputElement).value).toBe("recurrent");
    expect(screen.getByRole("button", { name: /Attention Is All You Need · Introduction/ })).toBeTruthy();
  });

  it("Ctrl+Shift+E opens Contents in Read and Files in Write, and closes it again", () => {
    render(<App />);
    const keys = { key: "E", code: "KeyE", ctrlKey: true, shiftKey: true };
    fireEvent.keyDown(window, keys);
    expect(screen.getByRole("complementary", { name: "Mục lục" })).toBeTruthy();
    fireEvent.keyDown(window, keys);
    expect(screen.queryByRole("complementary")).toBeNull();
    fireEvent.click(screen.getByRole("radio", { name: "Viết LaTeX" }));
    fireEvent.keyDown(window, keys);
    expect(screen.getByRole("complementary", { name: "Tệp của dự án" })).toBeTruthy();
  });

  it("Ctrl+Shift+F opens Search from inside the editor", async () => {
    projects = [thesis];
    tree = [{ path: "main.tex", kind: "file", size: 5 }];
    writeProject("main.tex");
    render(<App />);
    await vi.waitFor(() => expect(document.querySelector(".cm-content")).not.toBeNull());
    const content = document.querySelector(".cm-content") as HTMLElement;
    const event = createEvent.keyDown(content, { key: "F", code: "KeyF", ctrlKey: true, shiftKey: true });
    fireEvent(content, event);
    expect(screen.getByRole("complementary", { name: "Tìm kiếm" })).toBeTruthy();
    expect(event.defaultPrevented).toBe(true);
  });

  it("Ctrl+F alone does not open Search", () => {
    render(<App />);
    fireEvent.keyDown(window, { key: "f", code: "KeyF", ctrlKey: true });
    expect(screen.queryByRole("complementary")).toBeNull();
  });

  it("Ctrl+Shift+B does not toggle the panel", () => {
    render(<App />);
    fireEvent.keyDown(window, { key: "B", code: "KeyB", ctrlKey: true, shiftKey: true });
    expect(screen.queryByRole("complementary")).toBeNull();
  });

  it("shows the PDF toolbar across both panes, and above the PDF with only the PDF shown", async () => {
    wide();
    projects = [thesis];
    tree = [{ path: "main.tex", kind: "file", size: 5 }];
    writeProject("main.tex");
    render(<App />);
    const bar = await screen.findByRole("toolbar", { name: "Công cụ PDF" });
    const panes = () => document.querySelectorAll(".write-panes > .pane");
    expect(bar.closest(".write-panes > .pane-toolbar")).toBeTruthy();
    expect(panes()[0]?.contains(bar)).toBe(false);
    expect(await within(bar).findByText("main.tex", { selector: ".file-chip *" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Bố cục" }));
    fireEvent.click(screen.getByRole("menuitemradio", { name: /^Chỉ PDF/ }));
    const moved = await screen.findByRole("toolbar", { name: "Công cụ PDF" });
    expect(panes()[1]?.contains(moved)).toBe(true);
    expect(moved.querySelector(".file-chip")).toBeNull();
  });

  describe("LaTeX projects", () => {
    it("the Library lists projects; opening one switches to write mode with its name", async () => {
      projects = [thesis];
      render(<App />);
      fireEvent.click(screen.getByRole("button", { name: "Thư viện" }));
      fireEvent.click(await screen.findByRole("button", { name: "Luận văn" }));
      expect(savedShell().mode).toBe("write");
      expect(await screen.findByText("Luận văn", { selector: ".topbar *" })).toBeTruthy();
      await vi.waitFor(() =>
        expect(JSON.parse(localStorage.getItem("paperz.project") ?? "null")).toEqual({
          projectId: "luan-van",
          file: null,
          open: [],
        }),
      );
    });

    it("New project creates one and opens its main file", async () => {
      vi.mocked(newProject).mockImplementation(() => {
        projects = [thesis];
        return Promise.resolve(thesis);
      });
      render(<App />);
      fireEvent.click(screen.getByRole("button", { name: "Thư viện" }));
      fireEvent.click(await screen.findByRole("button", { name: "Dự án mới" }));
      fireEvent.change(screen.getByLabelText("Tên dự án"), { target: { value: "Luận văn" } });
      fireEvent.click(screen.getByRole("button", { name: "Tạo" }));
      await vi.waitFor(() => expect(savedShell().mode).toBe("write"));
      expect(newProject).toHaveBeenCalledWith("Luận văn", "xe_latex");
      expect(JSON.parse(localStorage.getItem("paperz.project") ?? "null")).toMatchObject({
        projectId: "luan-van",
        file: "main.tex",
      });
    });

    it("Xuất PDF dịch makes a project from the open paper", async () => {
      vi.mocked(newProjectFromPaper).mockImplementation(() => {
        projects = [thesis];
        return Promise.resolve({ project: thesis, untranslated: 0 });
      });
      vi.mocked(newProjectFromSource).mockImplementation(() => {
        projects = [thesis];
        return Promise.resolve({
          project: thesis,
          units: [],
          translated: 0,
          culprits: [],
          compile: null,
          original_fails: false,
        });
      });
      await openPaper();
      const make = await screen.findByRole("button", { name: "Xuất PDF dịch" });
      await vi.waitFor(() => expect((make as HTMLButtonElement).disabled).toBe(false));
      fireEvent.click(make);
      expect((screen.getByLabelText(/Bài báo đang mở/) as HTMLInputElement).checked).toBe(true);
      fireEvent.click(screen.getByRole("button", { name: "Tạo" }));
      await vi.waitFor(() => expect(savedShell().mode).toBe("write"));
      // The paper is from arXiv LaTeX, so it keeps its own layout by default.
      expect(newProjectFromSource).toHaveBeenCalledWith(overview.doc_id, "", "place");
      expect(newProjectFromPaper).not.toHaveBeenCalled();
    });
  });

  it("deleting the open paper closes it; deleting the open project leaves none open", async () => {
    projects = [thesis];
    localStorage.setItem(
      "paperz.project",
      JSON.stringify({ projectId: "luan-van", file: null, open: [] }),
    );
    vi.mocked(deleteProject).mockImplementation(() => {
      projects = [];
      return Promise.resolve();
    });
    await openPaper();
    fireEvent.click(screen.getByRole("button", { name: "Đổi tên hoặc xoá Luận văn" }));
    fireEvent.click(screen.getByRole("button", { name: "Xoá" }));
    fireEvent.click(screen.getByRole("button", { name: "Xoá" }));
    await vi.waitFor(() =>
      expect(JSON.parse(localStorage.getItem("paperz.project") ?? "{}").projectId).toBeNull(),
    );
    expect(deleteProject).toHaveBeenCalledWith("luan-van");
    fireEvent.click(screen.getByRole("button", { name: "Đổi tên hoặc xoá Attention Is All You Need" }));
    fireEvent.click(screen.getByRole("button", { name: "Xoá" }));
    fireEvent.click(screen.getByRole("button", { name: "Xoá" }));
    await vi.waitFor(() => expect(screen.queryByText("Recurrent models.")).toBeNull());
    expect(deletePaper).toHaveBeenCalledWith("d1");
  });

  describe("opening a folder", () => {
    const scanned = (...paths: string[]) => ({
      folder: "D:\\paper",
      name: "paper",
      candidates: paths.map((path) => ({ path, has_pdf: true })),
    });

    beforeEach(() => {
      vi.mocked(pickFolder).mockReset().mockResolvedValue("D:\\paper");
      vi.mocked(scanFolder).mockReset();
      vi.mocked(openFolderProject)
        .mockReset()
        .mockImplementation(() => {
          projects = [thesis];
          return Promise.resolve({ project: thesis, file: "main.tex" });
        });
    });

    async function fromBlankScreen() {
      render(<App />);
      fireEvent.click(screen.getByRole("radio", { name: "Viết LaTeX" }));
      fireEvent.click(await screen.findByRole("button", { name: "Mở folder…" }));
    }
    const opened = () =>
      vi.waitFor(() =>
        expect(JSON.parse(localStorage.getItem("paperz.project") ?? "null")).toMatchObject({
          projectId: "luan-van",
          file: "main.tex",
        }),
      );

    it("opens the only .tex of a folder directly", async () => {
      vi.mocked(scanFolder).mockResolvedValue(scanned("main.tex"));
      await fromBlankScreen();
      await opened();
      expect(scanFolder).toHaveBeenCalledWith("D:\\paper");
      expect(openFolderProject).toHaveBeenCalledWith("D:\\paper", {
        translation: "main.tex",
        original: null,
        use_existing_pdf: true,
      });
    });

    /** Opens a pair whose original is gone, ready for "Chọn lại…". */
    async function withOriginalGone(folder = "D:\\work\\VI") {
      vi.mocked(scanFolder).mockResolvedValue(scanned("main.tex"));
      vi.mocked(projectOriginal).mockRejectedValue("original_missing");
      vi.mocked(openFolderProject).mockImplementation(() => {
        const meta: ProjectMeta = {
          ...thesis,
          folder,
          original_pdf: "disk",
          disk_original: { tex: "D:\\work\\EN\\old.tex" },
          use_existing_pdf: true,
        };
        projects = [meta];
        return Promise.resolve({ project: meta, file: "main.tex" });
      });
      localStorage.setItem("paperz.pdfView", JSON.stringify({ "luan-van": "original" }));
      await fromBlankScreen();
      await opened();
      const again = await screen.findByRole("button", { name: "Chọn lại…" });
      vi.mocked(openFolderProject).mockClear();
      vi.mocked(scanFolder).mockClear();
      return again;
    }

    it("chooses the original again as a file, keeping the pair", async () => {
      const again = await withOriginalGone();
      vi.mocked(pickTexFile).mockResolvedValueOnce("d:\\Work\\source\\en\\paper.tex");
      fireEvent.click(again);
      await vi.waitFor(() =>
        expect(openFolderProject).toHaveBeenCalledWith("D:\\work", {
          translation: "VI/main.tex",
          original: "source/en/paper.tex",
          use_existing_pdf: true,
        }),
      );
      expect(scanFolder).not.toHaveBeenCalled();
    });

    it("changes nothing when choosing the original is cancelled", async () => {
      const again = await withOriginalGone();
      vi.mocked(pickTexFile).mockClear();
      fireEvent.click(again);
      await vi.waitFor(() => expect(pickTexFile).toHaveBeenCalled());
      await act(() => Promise.resolve());
      expect(openFolderProject).not.toHaveBeenCalled();
      expect(screen.queryByText(/không cùng ổ đĩa/)).toBeNull();
    });

    it("leaves the pair alone for an original on another drive", async () => {
      const again = await withOriginalGone();
      vi.mocked(pickTexFile).mockResolvedValueOnce("E:\\en\\paper.tex");
      fireEvent.click(again);
      expect(await screen.findByText(/không cùng ổ đĩa/)).toBeTruthy();
      expect(openFolderProject).not.toHaveBeenCalled();
    });

    it("says why the chosen original could not be opened", async () => {
      const again = await withOriginalGone();
      vi.mocked(openFolderProject).mockRejectedValue("invalid_path");
      vi.mocked(pickTexFile).mockResolvedValueOnce("D:\\work\\VI\\old.tex");
      fireEvent.click(again);
      expect(await screen.findByText(/nằm trong một dự án của PaperZ/)).toBeTruthy();
      expect(openFolderProject).toHaveBeenCalledWith("D:\\work\\VI", {
        translation: "main.tex",
        original: "old.tex",
        use_existing_pdf: true,
      });
    });

    it("refuses the translation itself as its original, without asking the app", async () => {
      const again = await withOriginalGone();
      vi.mocked(pickTexFile).mockResolvedValueOnce("d:/WORK/vi/MAIN.tex");
      fireEvent.click(again);
      expect(await screen.findByText(/chính là bản dịch/)).toBeTruthy();
      expect(openFolderProject).not.toHaveBeenCalled();
    });

    it("says when the folder has no .tex", async () => {
      vi.mocked(scanFolder).mockResolvedValue(scanned());
      await fromBlankScreen();
      expect((await screen.findByRole("alert")).textContent).toContain("Không tìm thấy file .tex");
      expect(openFolderProject).not.toHaveBeenCalled();
    });

    it("says why the folder could not be read", async () => {
      vi.mocked(scanFolder).mockRejectedValue("not_found");
      await fromBlankScreen();
      expect((await screen.findByRole("alert")).textContent).toContain("Không tìm thấy");
    });

    it("asks to confirm a pair, then opens it", async () => {
      vi.mocked(scanFolder).mockResolvedValue({
        ...scanned("EN/a.tex", "VI/a.tex"),
        original: 0,
        translation: 1,
      });
      await fromBlankScreen();
      fireEvent.click(await screen.findByRole("button", { name: "Mở" }));
      await opened();
      expect(openFolderProject).toHaveBeenCalledWith("D:\\paper", {
        translation: "VI/a.tex",
        original: "EN/a.tex",
        use_existing_pdf: true,
      });
      expect(screen.queryByRole("combobox", { name: "Bản gốc" })).toBeNull();
    });

    it("Escape leaves the confirm step", async () => {
      vi.mocked(scanFolder).mockResolvedValue(scanned("a.tex", "b.tex"));
      await fromBlankScreen();
      await screen.findByRole("combobox", { name: "Bản gốc" });
      fireEvent.keyDown(document.body, { key: "Escape" });
      expect(screen.queryByRole("combobox", { name: "Bản gốc" })).toBeNull();
    });
  });

  describe("the paper's PDFs in read mode", () => {
    const translated: ProjectMeta = {
      ...thesis,
      id: "ban-dich",
      source_doc: "d1",
      original_pdf: "paper",
    };

    it("offers the export when there is no translated PDF yet", async () => {
      projects = [thesis];
      await openPaper();
      fireEvent.click(screen.getByRole("radio", { name: "PDF song song" }));
      expect(await screen.findByText("Bài này chưa có PDF dịch")).toBeTruthy();
      expect(screen.queryByText("Recurrent models.")).toBeNull();
      fireEvent.click(screen.getByRole("button", { name: "Mục lục" }));
      fireEvent.click(await screen.findByRole("button", { name: "Introduction" }));
      expect(await screen.findByText("Recurrent models.")).toBeTruthy();
    });

    it("shows the newest one beside the original, even if the text showed one side", async () => {
      projects = [
        { ...translated, id: "cu", created_at: "2026-12-15T00:00:00.000Z" },
        translated,
        thesis,
      ];
      vi.mocked(projectOriginal).mockReset().mockRejectedValue("paper_missing");
      localStorage.setItem("paperz.shell", JSON.stringify({ layout: "right" }));
      render(<App />);
      fireEvent.click(screen.getByRole("button", { name: "Thư viện" }));
      fireEvent.click(await screen.findByText("Attention Is All You Need"));
      fireEvent.click(screen.getByRole("radio", { name: "PDF song song" }));
      expect(await screen.findByRole("region", { name: "Bản gốc" })).toBeTruthy();
      expect(screen.getByRole("region", { name: "Bản dịch" })).toBeTruthy();
      expect(projectOriginal).toHaveBeenCalledWith("ban-dich");
      expect(savedShell().layout).toBe("both");
      fireEvent.click(screen.getByRole("radio", { name: "Bản dịch" }));
      expect(screen.queryByRole("region", { name: "Bản gốc" })).toBeNull();
    });

    const openPdfs = async () => {
      await openPaper();
      fireEvent.click(screen.getByRole("radio", { name: "PDF song song" }));
      const run = await screen.findByRole("button", { name: "Dịch" });
      await vi.waitFor(() => expect((run as HTMLButtonElement).disabled).toBe(false));
      fireEvent.click(run);
    };
    const asked = () => vi.mocked(translateSection).mock.calls.map((call) => call[1]);

    it("Dịch translates every section that lacks translations", async () => {
      vi.mocked(translateSection).mockResolvedValue([]);
      await openPdfs();
      expect(await screen.findByText(/xuất PDF để thấy bản dịch mới/)).toBeTruthy();
      expect(asked()).toEqual(["s1", "s2"]);
      expect(vi.mocked(translateSection).mock.calls[0]?.[3]).toEqual({
        retranslate: false,
        overwriteHuman: false,
      });
      expect(screen.getByRole("button", { name: "Dịch" })).toBeTruthy();
    });

    it("Dừng ends the whole run, not only the section it is at", async () => {
      let end: () => void = () => {};
      // The section finishes just as Stop is pressed, so nothing is rejected.
      vi.mocked(translateSection).mockImplementation(
        () => new Promise((resolve) => (end = () => resolve([]))),
      );
      vi.mocked(cancelTranslation).mockImplementation(() => {
        end();
        return Promise.resolve();
      });
      await openPdfs();
      fireEvent.click(screen.getByRole("button", { name: "Dừng" }));
      expect(await screen.findByText(/Đã dừng ở 0\/2/)).toBeTruthy();
      expect(asked()).toEqual(["s1"]);
    });

    it("an error ends the run and is shown", async () => {
      vi.mocked(translateSection).mockRejectedValue("model_not_set:careful");
      await openPdfs();
      expect(await screen.findByText(/Chưa chọn model dịch/)).toBeTruthy();
      expect(asked()).toEqual(["s1"]);
    });

    const fromSource = (made: typeof translated) => () => {
      projects = [made];
      return Promise.resolve({
        project: made,
        units: [],
        translated: 0,
        culprits: [],
        compile: null,
        original_fails: false,
      });
    };
    const makeWithTranslationFirst = async () => {
      localStorage.setItem("paperz.translateFirst", "1");
      await openPaper();
      const make = await screen.findByRole("button", { name: "Xuất PDF dịch" });
      await vi.waitFor(() => expect((make as HTMLButtonElement).disabled).toBe(false));
      fireEvent.click(make);
      const first = screen.getByLabelText(/đoạn còn thiếu trước, rồi xuất PDF/) as HTMLInputElement;
      expect(first.checked).toBe(true);
      fireEvent.click(screen.getByRole("button", { name: "Tạo" }));
    };

    it("translates what is missing first, then makes the translated PDF and shows it", async () => {
      vi.mocked(projectOriginal).mockReset().mockRejectedValue("paper_missing");
      vi.mocked(newProjectFromSource).mockImplementation(fromSource(translated));
      let finish: () => void = () => {};
      vi.mocked(translateSection).mockImplementation(
        () => new Promise((resolve) => (finish = () => resolve([]))),
      );
      await makeWithTranslationFirst();
      // The form is gone and the run is under way in the PDF view; nothing is made yet.
      expect(await screen.findByRole("button", { name: "Dừng" })).toBeTruthy();
      expect(savedShell().mode).toBe("read");
      expect(newProjectFromSource).not.toHaveBeenCalled();
      finish();
      await vi.waitFor(() => expect(asked()).toEqual(["s1", "s2"]));
      finish();
      await vi.waitFor(() =>
        expect(newProjectFromSource).toHaveBeenCalledWith(overview.doc_id, "", "place"),
      );
      expect(await screen.findByRole("region", { name: "Bản gốc" })).toBeTruthy();
      expect(screen.queryByText(/xuất PDF để thấy bản dịch mới/)).toBeNull();
    });

    it("makes no PDF when the run is stopped", async () => {
      vi.mocked(newProjectFromSource).mockImplementation(fromSource(translated));
      vi.mocked(translateSection).mockImplementation(() => new Promise(() => {}));
      vi.mocked(cancelTranslation).mockImplementation(() => Promise.resolve());
      vi.mocked(translateSection).mockImplementationOnce(() => Promise.reject("cancelled"));
      await makeWithTranslationFirst();
      expect(await screen.findByText(/Đã dừng ở 0\/2/)).toBeTruthy();
      expect(newProjectFromSource).not.toHaveBeenCalled();
    });

    it("says why the PDF could not be made after the translation", async () => {
      vi.mocked(translateSection).mockResolvedValue([]);
      vi.mocked(newProjectFromSource).mockRejectedValue("refused:main.tex:3");
      await makeWithTranslationFirst();
      expect(await screen.findByText(/chạy Lua hoặc đọc tệp ngoài thư mục \(main.tex:3\)/)).toBeTruthy();
    });

    it("opens after a translated PDF was made", async () => {
      vi.mocked(newProjectFromSource).mockImplementation(() => {
        projects = [translated];
        return Promise.resolve({
          project: translated,
          units: [],
          translated: 0,
          culprits: [],
          compile: null,
          original_fails: false,
        });
      });
      vi.mocked(projectOriginal).mockReset().mockRejectedValue("paper_missing");
      await openPaper();
      const make = await screen.findByRole("button", { name: "Xuất PDF dịch" });
      await vi.waitFor(() => expect((make as HTMLButtonElement).disabled).toBe(false));
      fireEvent.click(make);
      fireEvent.click(screen.getByRole("button", { name: "Tạo" }));
      expect(await screen.findByRole("region", { name: "Bản gốc" })).toBeTruthy();
      expect(savedShell().mode).toBe("read");
      fireEvent.click(screen.getByRole("button", { name: "Mở LaTeX" }));
      expect(savedShell().mode).toBe("write");
    });
  });

  describe("writing in a project", () => {
    it("opens a file from the Files panel, edits it and saves with Ctrl+S", async () => {
      projects = [thesis];
      tree = [{ path: "main.tex", kind: "file", size: 5 }];
      vi.mocked(readProjectFile).mockResolvedValue("\\section{A}");
      vi.mocked(writeProjectFile).mockResolvedValue();
      localStorage.setItem(
        "paperz.shell",
        JSON.stringify({ mode: "write", panel: "files", panelOpen: true }),
      );
      localStorage.setItem(
        "paperz.project",
        JSON.stringify({ projectId: "luan-van", file: null, open: [] }),
      );
      render(<App />);
      openPanel("Tệp của dự án");
      fireEvent.click(await screen.findByRole("button", { name: "main.tex" }));
      const content = await vi.waitFor(() => {
        const el = document.querySelector(".cm-content");
        if (!el) throw new Error("no editor");
        return el as HTMLElement;
      });
      expect(readProjectFile).toHaveBeenCalledWith("luan-van", "main.tex");
      const view = EditorView.findFromDOM(content);
      act(() => view?.dispatch({ changes: { from: view.state.doc.length, insert: " B" } }));
      expect(await screen.findByRole("img", { name: "chưa lưu" })).toBeTruthy();
      // The pick closed the panel; open it again to see the file's outline.
      openPanel("Tệp của dự án");
      expect(await screen.findByRole("button", { name: "A" })).toBeTruthy();
      fireEvent.keyDown(content, { key: "s", code: "KeyS", ctrlKey: true });
      expect(writeProjectFile).toHaveBeenCalledWith("luan-van", "main.tex", "\\section{A} B");
      await vi.waitFor(() => expect(screen.queryByRole("img", { name: "chưa lưu" })).toBeNull());
    });

    it("Trực quan shows the file read-only; a click goes back to its line in the code", async () => {
      projects = [thesis];
      tree = [{ path: "main.tex", kind: "file", size: 5 }];
      vi.mocked(readProjectFile).mockResolvedValue("\\section{Intro}\nHello.");
      localStorage.setItem(
        "paperz.shell",
        JSON.stringify({ mode: "write", panel: "files", panelOpen: true }),
      );
      localStorage.setItem(
        "paperz.project",
        JSON.stringify({ projectId: "luan-van", file: "main.tex", open: [] }),
      );
      render(<App />);
      openPanel("Tệp của dự án");
      await vi.waitFor(() => {
        if (!document.querySelector(".cm-content")) throw new Error("no editor");
      });
      fireEvent.click(screen.getByRole("radio", { name: "Trực quan" }));
      expect(await screen.findByRole("heading", { name: "Intro" })).toBeTruthy();
      expect(document.querySelector(".cm-content")).toBeNull();
      expect(localStorage.getItem("paperz.writeView")).toBe("visual");
      fireEvent.click(screen.getByText("Hello."));
      await vi.waitFor(() => {
        if (!document.querySelector(".cm-content")) throw new Error("no editor");
      });
      expect(screen.getByRole("radio", { name: "Mã" }).getAttribute("aria-checked")).toBe("true");
    });

    it("Ctrl+Enter saves, compiles and lists the errors", async () => {
      projects = [thesis];
      tree = [{ path: "main.tex", kind: "file", size: 5 }];
      vi.mocked(readProjectFile).mockResolvedValue("\\section{A}");
      vi.mocked(writeProjectFile).mockResolvedValue();
      vi.mocked(compileProject).mockResolvedValue({
        status: "failed",
        millis: 900,
        preview: false,
        log: "",
        messages: [{ severity: "error", file: "main.tex", line: 1, message: "Bad thing." }],
      });
      localStorage.setItem(
        "paperz.shell",
        JSON.stringify({ mode: "write", panel: "files", panelOpen: true }),
      );
      localStorage.setItem(
        "paperz.project",
        JSON.stringify({ projectId: "luan-van", file: "main.tex", open: [] }),
      );
      render(<App />);
      openPanel("Tệp của dự án");
      const content = await vi.waitFor(() => {
        const el = document.querySelector(".cm-content");
        if (!el) throw new Error("no editor");
        return el as HTMLElement;
      });
      const view = EditorView.findFromDOM(content);
      act(() => view?.dispatch({ changes: { from: view.state.doc.length, insert: "!" } }));
      fireEvent.keyDown(content, { key: "Enter", code: "Enter", ctrlKey: true });
      expect(await screen.findByText("Bad thing.")).toBeTruthy();
      expect(writeProjectFile).toHaveBeenCalledWith("luan-van", "main.tex", "\\section{A}!");
      expect(compileProject).toHaveBeenCalledWith("luan-van");
      expect(
        vi.mocked(writeProjectFile).mock.invocationCallOrder[0] ?? Infinity,
      ).toBeLessThan(vi.mocked(compileProject).mock.invocationCallOrder[0] ?? 0);
    });
  });
});
