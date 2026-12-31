import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  deleteApiKey,
  importArxiv,
  importDoi,
  importPdf,
  llmSettings,
  setApiKey,
  setModel,
  setReviewModel,
  listModels,
  checkModel,
  setOllamaUrl,
  listPapers,
  paperOverview,
  cancelTranslation,
  sectionView,
  paperAsset,
  translateSection,
  saveTranslation,
  keepLabel,
  setAsideList,
  reuseDraft,
  dropSetAside,
  glossaryTerms,
  addTerm,
  approveTerm,
  rejectTerm,
  deleteTerm,
  proposeSectionTerms,
  searchLibrary,
  texSettings,
  rediscoverTex,
  setCompileTimeout,
  agentConnection,
  listProjects,
  newProject,
  newTexFile,
  openTexFile,
  pickTexFile,
  pickFolder,
  projectExistingPdf,
  rebuildProjectOriginal,
  savePdfToFolder,
  scanFolder,
  openFolderProject,
  projectTree,
  readProjectFile,
  writeProjectFile,
  createProjectFile,
  createProjectDir,
  renameProjectPath,
  deletePaper,
  deleteProject,
  renamePaper,
  renameProject,
  deleteProjectPath,
  importProjectFile,
  pickUpload,
  compileProject,
  setProjectEngine,
  appVersion,
  checkUpdate,
  downloadUpdate,
  installUpdate,
  paperPdf,
  projectOriginal,
  projectPreview,
  readOriginalTex,
  syncProjectOriginal,
  readProjectBytes,
  exportProjectPdf,
  exportProjectZip,
  pickSavePdf,
  pickSaveZip,
  newProjectFromPaper,
  newProjectFromSource,
  newProjectFromPdf,
  readOverlayEdits,
  exportXliff,
  pickSaveXliff,
  pickXliff,
  importXliff,
  syncToPdf,
  syncToSource,
  type TranslateOptions,
} from "./api/commands";
import { AddPaper, pickPdf } from "./AddPaper";
import type {
  FileEntry,
  FolderChoice,
  FolderScan,
  PdfSpot,
  PaperOverview,
  OpenedTex,
  ProjectMeta,
  SearchHit,
  SectionView,
  SetAside,
} from "./api/generated";
import { ContentsPanel } from "./read/ContentsPanel";
import { applySave, startEdit, type EditTarget } from "./read/editing";
import { savedLabelMode } from "./read/labelMode";
import { LibraryPanel } from "./read/LibraryPanel";
import type { XliffApi } from "./read/XliffActions";
import { OverwriteBar } from "./read/OverwriteBar";
import { SetAsidePanel } from "./read/SetAsidePanel";
import { GlossaryPanel } from "./panels/GlossaryPanel";
import { SearchPanel, type SearchMemory } from "./panels/SearchPanel";
import { commonFolder, isOriginalFile, parentFolder, relativeIn, samePath } from "./write/commonFolder";
import { NewProject, projectErrorText, texErrorText } from "./write/NewProject";
import { OpenFolder } from "./write/OpenFolder";
import { EditorPane } from "./write/EditorPane";
import { FileChip } from "./write/FileChip";
import { currentHeading, outline } from "./write/outline";
import type { PdfJump } from "./write/PdfView";
import { earlierKeys, headingKey, matchSections } from "./write/sectionLink";
import { ProjectFiles } from "./write/ProjectFiles";
import { LanguageSection } from "./settings/LanguageSection";
import { ThemeSection } from "./settings/ThemeSection";
import { ZoomSection } from "./settings/ZoomSection";
import { EditorSection } from "./settings/EditorSection";
import { usePageZoomGuard, useZoomKeys } from "./shell/uiZoom";
import { useAppWidth } from "./shell/useAppWidth";
import { UpdateNotice } from "./update/UpdateNotice";
import { UpdateSection } from "./update/UpdateSection";
import { useUpdate, type UpdateApi } from "./update/useUpdate";
import { PdfPane, previewKind, type PdfPaneApi } from "./write/PdfPane";
import type { PagePoint } from "./write/PdfView";
import { useAutoCompile, useCompile, type CompileApi } from "./write/useCompile";
import {
  NO_PROJECT,
  loadProjectState,
  parentDirs,
  saveProjectState,
  toggleDir,
  type ProjectState,
} from "./write/projectState";
import { useOpenFile, type FileApi } from "./write/useOpenFile";
import { WritePanes } from "./write/WritePanes";
import { useGlossary, type GlossaryApi } from "./panels/useGlossary";
import { needsSettings, settingsMessage } from "./settingsErrors";
import { PaperPdf, comparableProject, type PaperPdfApi } from "./read/PaperPdf";
import { TranslateActions } from "./read/TranslateActions";
import { WaitNote } from "./read/WaitNote";
import {
  applyEvent,
  finishProgress,
  startPaperRun,
  startProgress,
  unitDone,
  type PaperRun,
  type TranslateProgress,
} from "./read/translate";
import { cachedLoader } from "./read/FigureView";
import { Reader, type Side } from "./Reader";
import { Settings } from "./settings/Settings";
import {
  clampPanelWidth,
  clampSplit,
  fitFor,
  loadShell,
  panelForMode,
  saveShell,
  shownLayout,
} from "./shell/layout";
import type { Layout, Mode, PanelId, ShellState } from "./shell/layout";
import { railClick } from "./shell/PanelButtons";
import { SidePanel } from "./shell/SidePanel";
import { TopBar } from "./shell/TopBar";
import { Blank } from "./shell/Blank";
import { QuickOpen } from "./shell/QuickOpen";
import type { QuickItem } from "./shell/quickList";
import { lastFileOf, loadRecent, recordRecent, type RecentEntry } from "./shell/recent";
import { Icon } from "./shell/icons";
import { SegmentedControl } from "./components/ui/segmented-control-clean";
import { ReaderSkeleton } from "./read/ReaderSkeleton";
import { useAsync } from "./useAsync";
import { appWindow } from "./WindowControls";
import type { TFunction } from "i18next";

const SIDE_KEY = "paperz.translationSide";
const windowActions = appWindow();

function savedSide(): Side {
  return localStorage.getItem(SIDE_KEY) === "left" ? "left" : "right";
}

const PANEL_TITLE: Record<PanelId, string> = {
  library: "shell.library",
  contents: "shell.contents",
  files: "shell.files",
  search: "shell.search",
  glossary: "shell.glossary",
  setAside: "aside.title",
};

const FILE_API: FileApi = { read: readProjectFile, write: writeProjectFile };
const COMPILE_API: CompileApi = { compile: compileProject };
const UPDATE_API: UpdateApi = {
  version: appVersion,
  check: checkUpdate,
  download: downloadUpdate,
  install: installUpdate,
};
const PDF_PANE_API: PdfPaneApi = {
  preview: projectPreview,
  original: projectOriginal,
  readBytes: readProjectBytes,
  existing: projectExistingPdf,
  saveToFolder: savePdfToFolder,
  rebuildOriginal: rebuildProjectOriginal,
  texFound: () => texSettings().then((s) => Boolean(s.status.install)),
  savePdf: async (projectId, name) => {
    const dest = await pickSavePdf(name);
    if (!dest) return false;
    await exportProjectPdf(projectId, dest);
    return true;
  },
  saveZip: async (projectId, name) => {
    const dest = await pickSaveZip(name);
    if (!dest) return false;
    await exportProjectZip(projectId, dest);
    return true;
  },
};
/** Read mode's PDF view: a project's PDFs, or the paper's own before there is one. */
const READ_PDF_API: PaperPdfApi = { ...PDF_PANE_API, paper: paperPdf };
/** "text" or "pdf": how read mode shows the paper. */
const READ_VIEW_KEY = "paperz.readView";
/** "code" or "visual": how write mode shows the open file. */
const WRITE_VIEW_KEY = "paperz.writeView";
/** Auto compile on or off ("1" = on); off unless the user turned it on. */
const AUTO_COMPILE_KEY = "paperz.autoCompile";

/** A block without an answer for this long gets a note: the model may be overloaded. */
const SLOW_MS = 60_000;

const XLIFF: XliffApi = {
  save: async (docId, title) => {
    const dest = await pickSaveXliff(`${title.trim() || "paper"}.xlf`);
    if (!dest) return false;
    await exportXliff(docId, dest);
    return true;
  },
  pick: () => pickXliff(),
  read: (docId, source, overwrite) => importXliff(docId, source, overwrite),
};

/** `path` after `from` was renamed to `to`, if `path` is `from` or inside it. */
function movedPath(path: string, from: string, to: string): string | null {
  if (path === from) return to;
  return path.startsWith(`${from}/`) ? to + path.slice(from.length) : null;
}

const GLOSSARY_API: GlossaryApi = {
  list: glossaryTerms,
  add: addTerm,
  approve: approveTerm,
  reject: rejectTerm,
  remove: deleteTerm,
  propose: proposeSectionTerms,
};

/** A failed translation, in the user's language: missing settings come as codes. */
function translateError(error: string, t: TFunction): string {
  return settingsMessage(error, t) ?? t("translate.stopped", { message: error });
}

/** A little past the usual double-click interval, so a double-click in the panel lying over
 * the panes reaches it before the first click closes it. */
const PICK_CLOSE_MS = 350;
const NO_ENTRIES: FileEntry[] = [];

export function App() {
  const { t } = useTranslation();
  useZoomKeys();
  usePageZoomGuard();
  const [shell, setShell] = useState<ShellState>(() => loadShell());
  const [papers, reloadPapers] = useAsync(listPapers, "papers");
  const [docId, setDocId] = useState<string | null>(null);
  // A view that replaces the panes (no modals): Add paper or Settings.
  const [screen, setScreen] = useState<"add" | "settings" | "newProject" | "openFolder" | null>(
    null,
  );
  // The folder whose files the confirm step offers, as it was picked.
  const [folder, setFolder] = useState<{ path: string; scan: FolderScan } | null>(null);
  // New project opened from "Tạo bản LaTeX" starts from the open paper.
  const [newFromPaper, setNewFromPaper] = useState(false);
  const adding = screen === "add";
  const setAdding = (on: boolean) => setScreen(on ? "add" : null);
  // Bumped after an import, so an open paper that was re-imported is read again.
  const [imports, setImports] = useState(0);
  const [chosenSection, setChosenSection] = useState<string | null>(null);
  const [side, setSide] = useState<Side>(savedSide);
  // A narrow window shows one pane; the one picked then is not stored, so the chosen layout
  // comes back when the window is wide again.
  const fit = fitFor(useAppWidth());
  const [narrowPick, setNarrowPick] = useState<"left" | "right" | null>(null);
  if (fit !== "narrow" && narrowPick !== null) setNarrowPick(null);
  const layout = shownLayout(shell.layout, fit, narrowPick, shell.mode, side);
  // The one translation running (or the last one, with its result) and its section.
  const [progress, setProgress] = useState<TranslateProgress | null>(null);
  // The last run over a whole paper, and whether it was asked to stop: `progress` follows the
  // section it is at.
  const [paperRun, setPaperRun] = useState<PaperRun | null>(null);
  const stopPaper = useRef(false);
  // The translated PDF made right after a whole-paper run ("translate first" when making it):
  // being made, made, or why not.
  const [paperExport, setPaperExport] = useState<
    { docId: string; state: "making" | "made" } | { docId: string; state: "failed"; message: string } | null
  >(null);
  const translating = progress?.running === true || paperRun?.running === true;
  // Whether the model has kept the running translation waiting for long.
  const [slow, setSlow] = useState(false);
  useEffect(() => {
    if (!translating) return;
    const timer = setTimeout(() => setSlow(true), SLOW_MS);
    return () => {
      clearTimeout(timer);
      setSlow(false);
    };
    // `progress` changes with every finished block, which starts the wait again.
  }, [translating, progress]);
  // Translate again was asked for a section holding your own edits: keep or replace them?
  const [askOverwrite, setAskOverwrite] = useState<{ docId: string; sectionId: string } | null>(
    null,
  );

  // The unit whose translation is open in the editor, and the text last sent to be saved.
  const [editing, setEditing] = useState<EditTarget | null>(null);
  const lastSaved = useRef("");
  // Why the last keep/translate switch of a figure label failed.
  const [labelError, setLabelError] = useState<{ labelId: string; message: string } | null>(null);
  // Dùng lại: the set-aside translation waiting for a block to be picked, and the question
  // asked when the picked block holds a translation you wrote.
  const [reusing, setReusing] = useState<{ docId: string; entry: SetAside } | null>(null);
  const [askReuse, setAskReuse] = useState<EditTarget | null>(null);
  // Bumped when the set-aside list changes here (drop, or a save that used an entry).
  const [asideVersion, setAsideVersion] = useState(0);

  useEffect(() => saveShell(shell), [shell]);

  const update = useCallback(
    (change: Partial<ShellState>) => setShell((s) => ({ ...s, ...change })),
    [],
  );
  const setMode = (mode: Mode) => update({ mode, panel: panelForMode(shell.panel, mode) });
  const togglePanel = useCallback(() => setShell((s) => ({ ...s, panelOpen: !s.panelOpen })), []);
  const closePanel = useCallback(() => update({ panelOpen: false }), [update]);
  /** The panel lies over the panes, so it closes once something in it was picked: after the
   * double-click interval, and not when that second click opened a field in it (a rename;
   * Search's own box, focused when it opens, is no such field). */
  const pickTimer = useRef<number | undefined>(undefined);
  // Search's query and hits outlive its panel, which closes on every hit.
  const searchMemory = useRef<SearchMemory>({ query: "", found: null });
  const rememberSearch = useCallback((memory: SearchMemory) => {
    searchMemory.current = memory;
  }, []);
  const recallSearch = useCallback(() => searchMemory.current, []);
  useEffect(() => () => window.clearTimeout(pickTimer.current), []);
  const picked = () => {
    window.clearTimeout(pickTimer.current);
    pickTimer.current = window.setTimeout(() => {
      const field = document.activeElement;
      if (field instanceof HTMLInputElement && field.type !== "search" && field.closest(".side.overlay"))
        return;
      closePanel();
    }, PICK_CLOSE_MS);
  };
  const chooseLayout = (next: Layout) => {
    if (fit !== "narrow") update({ layout: next });
    else if (next !== "both") setNarrowPick(next);
  };

  // Ctrl/Cmd+P shows or hides quick open. Caught before anything else hears it, so the
  // editors never get it and the webview never prints.
  const [quickOpen, setQuickOpen] = useState(false);
  const closeQuick = useCallback(() => setQuickOpen(false), []);
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      const p = e.code === "KeyP" || e.key.toLowerCase() === "p";
      if ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && p) {
        e.preventDefault();
        e.stopPropagation();
        setQuickOpen((open) => !open);
      }
    };
    window.addEventListener("keydown", key, true);
    return () => window.removeEventListener("keydown", key, true);
  }, []);

  // Ctrl/Cmd+B toggles the side panel, Ctrl/Cmd+Shift+E Files (Contents in read mode) and
  // Ctrl/Cmd+Shift+F Search; Escape closes the overwrite question, else Add paper or
  // Settings. Menus handle their own Escape first and stop it, so one press closes only the menu.
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      const mod = (e.ctrlKey || e.metaKey) && !e.altKey;
      // By code: Shift changes the key, and other layouts its letter.
      const shortcut: PanelId | null =
        mod && e.shiftKey ? (e.code === "KeyE" ? "files" : e.code === "KeyF" ? "search" : null) : null;
      if (shortcut) {
        e.preventDefault();
        setShell((s) => ({
          ...s,
          ...railClick(s, shortcut === "files" && s.mode === "read" ? "contents" : shortcut),
        }));
      } else if (mod && !e.shiftKey && e.key.toLowerCase() === "b") {
        e.preventDefault();
        togglePanel();
      } else if (e.key === "Escape") {
        if (askReuse !== null) setAskReuse(null);
        else if (reusing !== null) setReusing(null);
        else if (askOverwrite !== null) setAskOverwrite(null);
        else setScreen(null);
      }
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [togglePanel, askOverwrite, askReuse, reusing]);

  const [overview, reloadOverview] = useAsync<PaperOverview | null>(
    () => (docId ? paperOverview(docId) : Promise.resolve(null)),
    `overview:${docId}:${imports}`,
  );
  const sections = overview.status === "done" ? (overview.value?.sections ?? []) : [];
  // The chosen section if it belongs to this paper, else the first one.
  const sectionId = sections.some((s) => s.id === chosenSection)
    ? chosenSection
    : (sections[0]?.id ?? null);
  const [view, reloadView] = useAsync<SectionView | null>(
    () => (docId && sectionId ? sectionView(docId, sectionId) : Promise.resolve(null)),
    `section:${docId}:${sectionId}:${imports}`,
  );
  // Figures of the open paper; a new import may change them, so the cache goes with it.
  const loadAsset = useMemo(
    () => (docId ? cachedLoader((asset) => paperAsset(docId, asset)) : undefined),
    // eslint-disable-next-line react-hooks/exhaustive-deps -- `imports` is the reason to refetch
    [docId, imports],
  );

  const [asides, reloadAsides] = useAsync<SetAside[]>(
    () => (docId ? setAsideList(docId) : Promise.resolve([])),
    `aside:${docId}:${imports}:${asideVersion}`,
  );
  const asideCount = asides.status === "done" ? asides.value.length : 0;
  const glossary = useGlossary(GLOSSARY_API);
  // Write mode: the open project, its open file and expanded folders, kept across runs.
  const [project, setProject] = useState<ProjectState>(() => loadProjectState());
  useEffect(() => saveProjectState(project), [project]);
  const [projectsVersion, setProjectsVersion] = useState(0);
  const [projects] = useAsync(listProjects, `projects:${projectsVersion}`);
  const projectMeta =
    projects.status === "done" ? projects.value.find((p) => p.id === project.projectId) : undefined;
  const projectId = project.projectId;
  const openFile = useOpenFile(FILE_API, projectId, project.file, (file) =>
    setProject((p) => ({ ...p, file })),
  );
  const [treeVersion, setTreeVersion] = useState(0);
  const [tree] = useAsync(
    () => (projectId ? projectTree(projectId) : Promise.resolve([])),
    `tree:${projectId ?? ""}:${treeVersion}`,
  );
  // The last tree read of this project: it stays while the tree is read again.
  const [knownTree, setKnownTree] = useState<{ projectId: string; entries: FileEntry[] } | null>(null);
  if (tree.status === "done" && projectId && knownTree?.entries !== tree.value) {
    setKnownTree({ projectId, entries: tree.value });
  }
  // The open file is the original's: as the last tree says, or, before there is one, as the
  // pair's paths say.
  const openReadOnly = (() => {
    const file = project.file;
    if (!file) return false;
    if (knownTree?.projectId === projectId) {
      return knownTree.entries.some((e) => e.path === file && e.read_only === true);
    }
    const original = projectMeta?.disk_original;
    return Boolean(projectMeta?.folder && original && isOriginalFile(projectMeta.folder, file, original.tex));
  })();
  const currentText = openFile.current;
  const fileOutline = useMemo(
    () => (project.file?.endsWith(".tex") && currentText ? outline(currentText) : []),
    [project.file, currentText],
  );
  const [gotoLine, setGotoLine] = useState<
    { path: string; line: number; seq: number } | undefined
  >();
  const goto = (path: string, line: number) =>
    setGotoLine((g) => ({ path, line, seq: (g?.seq ?? 0) + 1 }));
  const compile = useCompile(COMPILE_API, projectId, openFile.save);
  // Work a restart would lose: a translation, an import or a project being made, an edit.
  const busy =
    translating ||
    editing !== null ||
    screen === "add" ||
    screen === "newProject" ||
    compile.run.status === "running";
  const updates = useUpdate(UPDATE_API, busy, openFile.save);
  const [autoCompile, setAutoCompile] = useState(
    () => localStorage.getItem(AUTO_COMPILE_KEY) === "1",
  );
  useAutoCompile(autoCompile, currentText, openFile.dirty, compile.compile);
  // A project image or PDF shown in the right pane instead of the compiled PDF.
  const [viewing, setViewing] = useState<{ projectId: string; path: string } | null>(null);
  const viewingPath = viewing && viewing.projectId === projectId ? viewing.path : null;

  // The recent list for quick open, written whenever something is opened by any route. An
  // entry is dropped once a loaded list shows it is gone.
  const keepRecent = useRef<(e: RecentEntry) => boolean>(() => true);
  useEffect(() => {
    keepRecent.current = (e) => {
      if (e.kind === "paper") {
        return papers.status !== "done" || papers.value.some((p) => p.doc_id === e.id);
      }
      if (e.kind === "project") {
        return projects.status !== "done" || projects.value.some((p) => p.id === e.id);
      }
      if (projects.status === "done" && !projects.value.some((p) => p.id === e.projectId)) {
        return false;
      }
      if (e.projectId !== projectId || tree.status !== "done") return true;
      return tree.value.some((f) => f.kind === "file" && f.path === e.id);
    };
  });
  useEffect(() => {
    if (docId) recordRecent({ kind: "paper", id: docId }, keepRecent.current);
  }, [docId]);
  useEffect(() => {
    if (projectId) recordRecent({ kind: "project", id: projectId }, keepRecent.current);
  }, [projectId]);
  useEffect(() => {
    if (projectId && project.file) {
      recordRecent({ kind: "file", id: project.file, projectId }, keepRecent.current);
    }
  }, [projectId, project.file]);
  useEffect(() => {
    if (!viewing) return;
    const { path, projectId: inProject } = viewing;
    recordRecent({ kind: "file", id: path, projectId: inProject }, keepRecent.current);
  }, [viewing]);
  const lastCompile =
    compile.run.status === "done"
      ? compile.run.result
      : compile.run.status === "running"
        ? compile.run.last
        : null;
  const errorLines = useMemo(
    () =>
      (lastCompile?.messages ?? [])
        .filter((m) => m.severity === "error" && m.file === project.file && m.line)
        .map((m) => m.line ?? 1),
    [lastCompile, project.file],
  );
  // Write mode shows the open file as code or "Trực quan" (read-only), remembered.
  const [writeView, setWriteView] = useState<"code" | "visual">(() =>
    localStorage.getItem(WRITE_VIEW_KEY) === "visual" ? "visual" : "code",
  );
  // Read mode shows the paper as text, or its PDFs beside each other, remembered.
  const [readView, setReadView] = useState<"text" | "pdf">(() =>
    localStorage.getItem(READ_VIEW_KEY) === "pdf" ? "pdf" : "text",
  );
  const chooseReadView = (view: "text" | "pdf") => {
    localStorage.setItem(READ_VIEW_KEY, view);
    setReadView(view);
    // The PDFs are there to be compared, whatever the text was set to.
    if (view === "pdf") update({ layout: "both" });
  };
  const chooseWriteView = (view: "code" | "visual") => {
    localStorage.setItem(WRITE_VIEW_KEY, view);
    setWriteView(view);
  };
  // SyncTeX: the editor's cursor line, the PDF's visible point, the place to show.
  const cursorLine = useRef(1);
  // The line of the outline heading the cursor is under: it changes only when the cursor
  // moves under another heading, so moving the cursor within one does not redraw the app.
  const [headingLine, setHeadingLine] = useState<number | null>(null);
  const markHeading = (line: number) => {
    const index = currentHeading(fileOutline, line);
    setHeadingLine(index === null ? null : (fileOutline[index]?.line ?? null));
  };
  // Another file opens with its cursor on the first line.
  useEffect(() => {
    cursorLine.current = 1;
  }, [projectId, project.file]);
  useEffect(() => {
    markHeading(cursorLine.current);
    // Only an edited or another outline moves the mark here; the cursor does in `onCursor`.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [fileOutline]);
  const pdfPoint = useRef<(() => PagePoint | null) | null>(null);
  const [syncTarget, setSyncTarget] = useState<{ spot: PdfSpot; seq: number } | null>(null);
  const [syncNote, setSyncNote] = useState<string | null>(null);
  /** Why the blank write screen's "open a .tex" or "open folder" failed. */
  const [texError, setTexError] = useState<string | null>(null);
  const [texInfo] = useAsync(
    () => (shell.mode === "write" ? texSettings() : Promise.resolve(null)),
    `tex:${shell.mode}`,
  );
  const synctexReady = texInfo.status === "done" && texInfo.value?.status.synctex === true;
  const syncFailed = (e: unknown) =>
    setSyncNote(String(e) === "no_synctex" ? t("write.noSynctex") : String(e));
  const toPdf = () => {
    if (!projectId || !project.file) return;
    setViewing(null);
    setSyncNote(null);
    syncToPdf(projectId, project.file, cursorLine.current).then((spot) => {
      if (spot) setSyncTarget((s) => ({ spot, seq: (s?.seq ?? 0) + 1 }));
      else setSyncNote(t("write.syncNotFound"));
    }, syncFailed);
  };
  const toSource = (point?: PagePoint) => {
    const at = point ?? pdfPoint.current?.();
    if (!projectId || !at) return;
    setSyncNote(null);
    syncToSource(projectId, at.page, at.x, at.y).then((spot) => {
      if (spot) openAt(spot.file, spot.line);
      else setSyncNote(t("write.syncNotFound"));
    }, syncFailed);
  };
  // A heading of a pair's translation also moves the original, while the PDF pane shows it.
  const originalShown = useRef(false);
  // The last heading picked, its place in the original for when bookmarks lack it, and the
  // headings before it there, for when SyncTeX does not know that place either.
  const sectionSeq = useRef(0);
  const sectionAt = useRef<{
    seq: number;
    projectId: string;
    line: number;
    earlier: { title: string; nth: number }[];
    /** Set once it went to a heading before it: why SyncTeX did not help (its error). */
    fellBack?: { why: unknown };
  } | null>(null);
  // Each jump asked of the original, the first one for a heading or one before it.
  const jumpSeq = useRef(0);
  const [originalJump, setOriginalJump] = useState<PdfJump | null>(null);
  const [originalTarget, setOriginalTarget] = useState<{ spot: PdfSpot; seq: number } | null>(null);
  const onOriginalShown = useCallback((shown: boolean) => {
    originalShown.current = shown;
    if (shown) return;
    // What was asked of an original now gone must not reach the next one shown.
    sectionSeq.current += 1;
    sectionAt.current = null;
    setOriginalJump(null);
    setOriginalTarget(null);
  }, []);
  const sectionNotFound = () => setSyncNote(t("compare.sectionNotFound"));
  const showSection = async (index: number) => {
    // `left`: the PDF pane is hidden.
    if (!projectMeta?.disk_original || !originalShown.current || layout === "left") return;
    const id = projectMeta.id;
    const seq = ++sectionSeq.current;
    setSyncNote(null);
    setOriginalTarget(null);
    // Only the original's main file is read, so only the main file's headings have a match.
    if (project.file !== projectMeta.main_file) {
      sectionNotFound();
      return;
    }
    let originalItems;
    try {
      originalItems = outline(await readOriginalTex(id));
    } catch {
      if (seq === sectionSeq.current) sectionNotFound();
      return;
    }
    if (seq !== sectionSeq.current) return;
    const match = matchSections(fileOutline, originalItems)[index] ?? null;
    const heading = match === null ? undefined : originalItems[match];
    if (match === null || !heading) {
      sectionNotFound();
      return;
    }
    const earlier = earlierKeys(originalItems, match);
    sectionAt.current = { seq, projectId: id, line: heading.line, earlier };
    setOriginalJump({ ...headingKey(originalItems, match), seq: ++jumpSeq.current });
  };
  const onJumpMissed = () => {
    const at = sectionAt.current;
    if (!at || at.seq !== sectionSeq.current) return;
    // Not even a heading before it has a bookmark.
    const nothing = (e?: unknown) => {
      // On purpose: a TeX without synctex says so, rather than "not found".
      if (String(e) === "no_synctex") syncFailed(e);
      else sectionNotFound();
    };
    if (at.fellBack) {
      nothing(at.fellBack.why);
      return;
    }
    // A heading with no bookmark (starred, a \paragraph) and no SyncTeX place goes to the
    // nearest heading before it that has a bookmark.
    const fallBack = (why?: unknown) => {
      const [first, ...rest] = at.earlier;
      if (!first) {
        nothing(why);
        return;
      }
      sectionAt.current = { ...at, fellBack: { why } };
      setOriginalJump({ ...first, also: rest, seq: ++jumpSeq.current });
    };
    syncProjectOriginal(at.projectId, at.line).then(
      (spot) => {
        if (at.seq !== sectionSeq.current) return;
        if (spot) setOriginalTarget({ spot, seq: at.seq });
        else fallBack();
      },
      (e: unknown) => {
        if (at.seq !== sectionSeq.current) return;
        fallBack(e);
      },
    );
  };
  /** Opens a project file at a line (from the compile log). */
  const openAt = (file: string, line: number) => {
    if (previewKind(file)) return;
    if (file === project.file) {
      goto(file, line);
      return;
    }
    void openFile.open(file).then((opened) => {
      if (opened) {
        setProject((p) => ({ ...p, open: [...new Set([...p.open, ...parentDirs(file)])] }));
        goto(file, line);
      }
    });
  };
  // A search hit to outline in the reader; cleared when you open another paper or section.
  const [focus, setFocus] = useState<{ blockId: string; seq: number } | null>(null);

  const swap = () => {
    const next: Side = side === "right" ? "left" : "right";
    localStorage.setItem(SIDE_KEY, next);
    setSide(next);
  };
  // Bumped by every open, so an answer that comes late for an earlier one is dropped.
  const navigation = useRef(0);
  const openPaper = (id: string) => {
    navigation.current += 1;
    setAdding(false);
    if (shell.mode !== "read") setMode("read");
    setDocId(id);
    setChosenSection(null);
    setFocus(null);
  };
  /** Opens a LaTeX project in write mode (keeping its open file if it was open already),
   *  after saving the file open in the editor. Resolves to whether it is open now. */
  const openProject = (id: string, file: string | null = null): Promise<boolean> => {
    navigation.current += 1;
    setScreen(null);
    if (shell.mode !== "write") setMode("write");
    if (project.projectId === id && file === null) return Promise.resolve(true);
    return openFile.save().then((saved) => {
      if (saved) setProject({ projectId: id, file, open: file ? parentDirs(file) : [] });
      return saved;
    });
  };
  // The latest `openProject`, for answers that arrive after a render: it saves the editor's
  // text as it is then.
  const openProjectNow = useRef(openProject);
  useEffect(() => {
    openProjectNow.current = openProject;
  });
  const bumpTree = () => setTreeVersion((n) => n + 1);
  /** The file panel's actions on the open project. */
  const fileActions = (id: string) => ({
    onToggle: (dir: string) => setProject((p) => toggleDir(p, dir)),
    onOpen: (path: string) => {
      if (previewKind(path)) setViewing({ projectId: id, path });
      else void openFile.open(path);
    },
    onNewFile: (path: string) =>
      createProjectFile(id, path).then(() => {
        bumpTree();
        void openFile.open(path);
      }),
    onNewDir: (path: string) =>
      createProjectDir(id, path).then(() => {
        bumpTree();
        setProject((p) => (p.open.includes(path) ? p : { ...p, open: [...p.open, path] }));
      }),
    onUpload: (dir: string) =>
      pickUpload().then((source) =>
        source ? importProjectFile(id, source, dir).then(bumpTree) : undefined,
      ),
    onRename: (from: string, to: string) => {
      const moved = project.file ? movedPath(project.file, from, to) : null;
      return (moved ? openFile.save() : Promise.resolve(true))
        .then((saved) => {
          if (!saved) throw new Error(openFile.saveError ?? "save failed");
          return renameProjectPath(id, from, to);
        })
        .then(() => {
          bumpTree();
          setProject((p) => ({
            ...p,
            file: moved ?? p.file,
            open: p.open.map((d) => movedPath(d, from, to) ?? d),
          }));
        });
    },
    onDelete: (path: string) =>
      deleteProjectPath(id, path).then(() => {
        bumpTree();
        if (project.file && movedPath(project.file, path, path) !== null) openFile.discard();
        setProject((p) => ({ ...p, open: p.open.filter((d) => movedPath(d, path, path) === null) }));
      }),
  });
  const imported = () => {
    reloadPapers();
    setImports((n) => n + 1);
  };
  /** Translates one section; resolves with why it ended early, if it did. */
  const runSection = (
    doc: string,
    section: string,
    options: TranslateOptions,
  ): Promise<{ stopped: boolean; error?: string }> => {
    setAskOverwrite(null);
    setProgress(startProgress(doc, section));
    return translateSection(doc, section, "careful", options, (event) => {
      setProgress((p) => (p ? applyEvent(p, event) : p));
      if (event.event === "block_finished") {
        const failed = event.report.result.result === "failed";
        const at = Date.now();
        setPaperRun((r) => (r?.running ? unitDone(r, failed, at) : r));
        reloadView();
        reloadOverview();
      }
    }).then(
      () => {
        setProgress((p) => (p ? finishProgress(p) : p));
        reloadPapers();
        return { stopped: false };
      },
      (error: unknown) => {
        const text = String(error);
        const stopped = text === "cancelled";
        setProgress((p) =>
          p
            ? stopped
              ? finishProgress(p, undefined, true)
              : finishProgress(p, text)
            : p,
        );
        reloadPapers();
        return stopped ? { stopped } : { stopped, error: text };
      },
    );
  };
  const translate = (options: TranslateOptions) => {
    if (!docId || !sectionId || translating) return;
    setPaperRun(null);
    setPaperExport(null);
    void runSection(docId, sectionId, options);
  };
  const unitsDone = sections.reduce((n, s) => n + s.translated_blocks, 0);
  const unitsTotal = sections.reduce((n, s) => n + s.translatable_blocks, 0);
  /** Translates what the open paper still lacks, section by section. */
  const translatePaper = async (): Promise<{ stopped: boolean; error?: string }> => {
    if (!docId || translating) return { stopped: true };
    const doc = docId;
    setPaperExport(null);
    const missing = sections.filter((s) => s.translated_blocks < s.translatable_blocks);
    stopPaper.current = false;
    const units = missing.reduce((n, s) => n + s.translatable_blocks - s.translated_blocks, 0);
    setPaperRun(startPaperRun(doc, units));
    let end: { stopped: boolean; error?: string } = { stopped: false };
    for (const section of missing) {
      end = await runSection(doc, section.id, { retranslate: false, overwriteHuman: false });
      if (stopPaper.current) end = { stopped: true };
      if (end.stopped || end.error !== undefined) break;
    }
    setPaperRun((r) => (r ? { ...r, ...end, running: false } : r));
    return end;
  };
  /** Translates what the open paper lacks, then makes its translated PDF with `make` (the
   *  New project form's choices) and shows it beside the original. Stopped or failed: no PDF. */
  const translateThenExport = async (make: () => Promise<ProjectMeta>) => {
    if (!docId || translating) return;
    const doc = docId;
    setScreen(null);
    if (!reading) setMode("read");
    chooseReadView("pdf");
    const end = await translatePaper();
    if (end.stopped || end.error !== undefined) return;
    setPaperExport({ docId: doc, state: "making" });
    make().then(
      () => {
        setPaperExport({ docId: doc, state: "made" });
        setProjectsVersion((n) => n + 1);
      },
      (error: unknown) =>
        setPaperExport({ docId: doc, state: "failed", message: projectErrorText(t, String(error)) }),
    );
  };
  const stopTranslating = () => {
    stopPaper.current = true;
    void cancelTranslation();
  };
  // Translations you wrote in the section on screen.
  const edited =
    view.status === "done" && view.value
      ? (view.value.heading_translation?.origin === "human" ? 1 : 0) +
        view.value.blocks
          .flatMap((b) => [b, ...(b.labels ?? [])])
          .filter((u) => u.translation?.origin === "human").length
      : 0;
  const translateAgain = () => {
    if (!docId || !sectionId) return;
    if (edited > 0) setAskOverwrite({ docId, sectionId });
    else translate({ retranslate: true, overwriteHuman: false });
  };
  const save = (target: EditTarget, text: string, replaces: string | null) => {
    lastSaved.current = text;
    setEditing({ ...target, saving: true, error: null });
    const same = (e: EditTarget | null) =>
      e !== null && e.docId === target.docId && e.blockId === target.blockId;
    saveTranslation(target.docId, target.blockId, text, {
      replaces,
      fromSetAside: target.fromSetAside,
    }).then(
      (result) => {
        setEditing((e) => (same(e) && e ? applySave(e, result) : e));
        if (result.outcome === "saved") {
          reloadView();
          reloadOverview();
          reloadPapers();
          if (target.fromSetAside !== null) setAsideVersion((n) => n + 1);
        }
      },
      (error: unknown) =>
        setEditing((e) => (same(e) && e ? { ...e, saving: false, error: String(error) } : e)),
    );
  };
  const switchLabel = (labelId: string, kept: boolean) => {
    if (!docId) return;
    setLabelError(null);
    keepLabel(docId, labelId, kept).then(
      () => {
        reloadView();
        reloadPapers();
      },
      (error: unknown) => setLabelError({ labelId, message: String(error) }),
    );
  };
  const editAt = (blockId: string) => {
    if (view.status === "done" && view.value) setEditing(startEdit(view.value, blockId));
  };
  /** Opens a row of quick open, by the same routes as the panels. */
  const openQuick = (item: QuickItem) => {
    navigation.current += 1;
    const asked = navigation.current;
    const mainFile = (id: string) =>
      (projects.status === "done" ? projects.value.find((p) => p.id === id)?.main_file : null) ??
      null;
    switch (item.kind) {
      case "paper":
        openPaper(item.id);
        return;
      case "project": {
        // Another project opens at the text file last opened in it, if it is still there.
        if (item.id === projectId) return void openProject(item.id);
        const recentText = loadRecent().filter((e) => e.kind !== "file" || !previewKind(e.id));
        const last = lastFileOf(recentText, item.id);
        const fallback = mainFile(item.id);
        if (!last) return void openProject(item.id, fallback);
        void projectTree(item.id)
          .then(
            (files) => (files.some((f) => f.kind === "file" && f.path === last) ? last : fallback),
            () => fallback,
          )
          .then((file) => {
            // Something else was opened meanwhile: stay there.
            if (asked === navigation.current) void openProjectNow.current(item.id, file);
          });
        return;
      }
      case "file":
        if (item.projectId === projectId) {
          setScreen(null);
          if (shell.mode !== "write") setMode("write");
          // Its folders open in Files, as when a file is opened from elsewhere.
          const dirs = parentDirs(item.id);
          setProject((p) => ({ ...p, open: [...p.open, ...dirs.filter((d) => !p.open.includes(d))] }));
          fileActions(item.projectId).onOpen(item.id);
        } else if (previewKind(item.id)) {
          const path = item.id;
          const inProject = item.projectId;
          void openProject(inProject, mainFile(inProject)).then((opened) => {
            if (opened) setViewing({ projectId: inProject, path });
          });
        } else {
          void openProject(item.projectId, item.id);
        }
        return;
      case "section":
        setScreen(null);
        if (shell.mode !== "read") setMode("read");
        chooseReadView("text");
        setChosenSection(item.id);
        setFocus(null);
        return;
    }
  };
  const quickRecent = useMemo(() => (quickOpen ? loadRecent() : []), [quickOpen]);
  const quickSources = useMemo(
    () => ({
      papers: papers.status === "done" ? papers.value : [],
      projects: projects.status === "done" ? projects.value : [],
      openProject:
        projectId && tree.status === "done" ? { id: projectId, tree: tree.value } : null,
      openPaper:
        docId && overview.status === "done" && overview.value
          ? { docId, title: overview.value.title, sections: overview.value.sections }
          : null,
      recent: quickRecent,
    }),
    [papers, projects, projectId, tree, docId, overview, quickRecent],
  );
  /** What quick open leaves out before anything is typed: the paper being read, or the file
   *  (else the project) being written. */
  const quickCurrent: RecentEntry | null =
    shell.mode === "read"
      ? docId
        ? { kind: "paper", id: docId }
        : null
      : projectId
        ? viewingPath
          ? { kind: "file", id: viewingPath, projectId }
          : project.file
            ? { kind: "file", id: project.file, projectId }
            : { kind: "project", id: projectId }
        : null;
  /** Opens a search hit: its paper and section in read mode, its block outlined. */
  const openHit = (hit: SearchHit) => {
    navigation.current += 1;
    setScreen(null);
    if (shell.mode !== "read") setMode("read");
    setDocId(hit.doc_id);
    chooseReadView("text");
    setChosenSection(hit.section_id ?? null);
    setFocus(hit.block_id ? { blockId: hit.block_id, seq: (focus?.seq ?? 0) + 1 } : null);
  };
  const startReuse = (entry: SetAside) => {
    if (!docId) return;
    setEditing(null);
    setAskReuse(null);
    setScreen(null);
    setReusing({ docId, entry });
    chooseReadView("text");
    if (entry.section_id) setChosenSection(entry.section_id);
  };
  /** Opens the editor on `target` with the set-aside text prepared for it. */
  const openReuse = (entry: SetAside, target: EditTarget) => {
    setReusing(null);
    setAskReuse(null);
    const opened = { ...target, fromSetAside: entry.id };
    reuseDraft(target.docId, entry.id, target.blockId).then(
      (draft) => setEditing({ ...opened, initial: draft }),
      (error: unknown) => setEditing({ ...opened, error: String(error) }),
    );
  };
  const pick = (blockId: string) => {
    if (!reusing || view.status !== "done" || !view.value) return;
    const target = startEdit(view.value, blockId);
    if (!target) return;
    // A translation you wrote is replaced only once you say so.
    if (target.replaces !== null) setAskReuse(target);
    else openReuse(reusing.entry, target);
  };
  const dropAside = (entry: SetAside) => {
    if (!docId) return;
    dropSetAside(docId, entry.id).then(
      () => setAsideVersion((n) => n + 1),
      () => reloadAsides(),
    );
  };
  const shownReusing = reusing && reusing.docId === docId && !screen ? reusing : null;

  // The editor belongs to the section on screen; another section, paper or screen closes it.
  const shownEditing =
    editing && !screen && editing.docId === docId && editing.sectionId === sectionId
      ? editing
      : undefined;

  const source = overview.status === "done" ? overview.value?.source.kind : undefined;
  const openPaperInfo =
    overview.status === "done" && overview.value
      ? {
          docId: overview.value.doc_id,
          title: overview.value.title,
          latex: overview.value.source.kind === "arxiv_latex",
          pdf: overview.value.source.kind === "pdf_basic" || overview.value.source.kind === "pdf_full",
        }
      : null;
  const paperOverviewState =
    overview.status === "done"
      ? overview.value
        ? { status: "done" as const, value: overview.value }
        : undefined
      : overview;

  const reading = shell.mode === "read";
  const readingPdf = reading && readView === "pdf";
  const pdfProject =
    docId && projects.status === "done" ? comparableProject(projects.value, docId) : null;
  const original = t("reader.original");
  const translation = t("reader.translation");
  const paneNames: [string, string] = reading
    ? side === "right"
      ? [original, translation]
      : [translation, original]
    : [t("write.editor"), t("write.pdf")];
  const title =
    screen === "settings"
      ? t("settings.title")
      : screen === "newProject"
        ? t("newProject.title")
        : screen === "openFolder"
          ? t("openFolder.title")
          : !reading
            ? (projectMeta?.name ?? "")
            : adding
      ? t("add.title")
      : overview.status === "done" && overview.value
        ? overview.value.title
        : "";
  const pdfTag = reading && !screen && (source === "pdf_basic" || source === "pdf_full") && (
    <span className="tag" title={t("topbar.pdfHint")}>
      {t("topbar.pdf")}
    </span>
  );

  const shownProgress =
    progress && progress.docId === docId && progress.sectionId === sectionId ? progress : undefined;
  const shownRun = paperRun && paperRun.docId === docId ? paperRun : undefined;
  const shownExport = paperExport && paperExport.docId === docId ? paperExport : undefined;
  const runError = shownProgress?.error ?? shownRun?.error;
  const runCount = { done: unitsDone, total: unitsTotal };
  const runningSection =
    translating && shownProgress?.running ? sections.find((s) => s.id === shownProgress.sectionId) : undefined;
  const runStatus =
    shownRun &&
    [
      shownRun.running
        ? runningSection
          ? t("translate.runningIn", {
              ...runCount,
              section: runningSection.heading.trim() || t("sidebar.untitled"),
            })
          : t("translate.running", runCount)
        : shownRun.stopped || shownRun.error !== undefined
          ? t("translate.stoppedAt", runCount)
          : t("sidebar.progress", runCount),
      ...(shownRun.running && shownRun.leftMs !== undefined && shownProgress?.waitUntil === undefined
        ? [
            shownRun.leftMs < 60_000
              ? t("translate.leftUnderMinute")
              : t("translate.left", { count: Math.ceil(shownRun.leftMs / 60_000) }),
          ]
        : []),
      ...(shownRun.failed > 0 ? [t("translate.failed", { count: shownRun.failed })] : []),
      ...(shownRun.running || shownExport?.state === "made"
        ? []
        : shownExport?.state === "making"
          ? [t("translate.exporting")]
          : shownExport?.state === "failed"
            ? [shownExport.message]
            : [t("compare.exportToSee")]),
    ].join(" · ");
  const viewSwitch = reading ? (
    <SegmentedControl<"text" | "pdf">
      variant="tray"
      aria-label={t("reader.view")}
      value={readView}
      onChange={chooseReadView}
      options={[
        { value: "text", label: t("reader.viewText") },
        { value: "pdf", label: t("reader.viewPdf") },
      ]}
    />
  ) : (
    projectId && (
      <SegmentedControl<"code" | "visual">
        variant="tray"
        aria-label={t("write.view")}
        value={writeView}
        onChange={chooseWriteView}
        options={[
          { value: "code", label: t("write.code") },
          { value: "visual", label: t("write.visual") },
        ]}
      />
    )
  );
  const actions = reading && (
    <>
      {readingPdf ? (
        <TranslateActions
          scope="paper"
          hint={
            unitsTotal > 0 && unitsDone >= unitsTotal
              ? t("translate.paperDone")
              : t("translate.paperHint")
          }
          onTranslate={() => void translatePaper()}
          onStop={stopTranslating}
          running={translating}
          disabled={
            screen !== null || !docId || unitsDone >= unitsTotal || shownExport?.state === "making"
          }
        />
      ) : (
        <TranslateActions
          onTranslate={() => translate({ retranslate: false, overwriteHuman: false })}
          onRetranslate={translateAgain}
          onStop={stopTranslating}
          running={translating}
          disabled={screen !== null || !docId || !sectionId}
        />
      )}
      <button
        type="button"
        className="tbtn"
        title={t("translate.makeLatexHint")}
        disabled={screen !== null || !openPaperInfo}
        onClick={() => {
          setNewFromPaper(true);
          setScreen("newProject");
        }}
      >
        <Icon name="tex" />
        <span className="tbtn-label">{t("translate.makeLatex")}</span>
      </button>
    </>
  );

  const removePaper = (id: string) =>
    deletePaper(id).then(() => {
      if (docId === id) setDocId(null);
      reloadPapers();
    });
  const removeProject = (id: string) =>
    deleteProject(id).then(() => {
      setProject((p) => (p.projectId === id ? NO_PROJECT : p));
      setProjectsVersion((n) => n + 1);
    });
  /** A `.tex` on the machine, opened as a project (listed again) at that file. */
  const openedTex = (opened: OpenedTex) => {
    setProjectsVersion((n) => n + 1);
    return openProject(opened.project.id, opened.file);
  };
  const askTex = (): Promise<OpenedTex | null> =>
    pickTexFile().then((path) => (path ? openTexFile(path) : null));
  const openTex = () =>
    askTex().then((opened) => {
      if (opened) void openedTex(opened);
    });
  const openFolderChoice = (path: string, choice: FolderChoice) =>
    openFolderProject(path, choice).then(async (opened) => {
      await openedTex(opened);
    });
  /** A folder on the machine: its only `.tex` is opened at once, several are asked about.
   *  Rejects with an error code, `no_tex` when it has none. */
  const openFolder = async () => {
    const path = await pickFolder();
    if (!path) return;
    const scan = await scanFolder(path);
    const [first, ...others] = scan.candidates;
    if (!first) throw "no_tex";
    if (others.length === 0) {
      await openFolderChoice(path, {
        translation: first.path,
        original: null,
        use_existing_pdf: first.has_pdf,
      });
      return;
    }
    setFolder({ path, scan });
    setScreen("openFolder");
  };
  /** For a pair whose original is gone: asks for its `.tex`, and opens the pair again with
   *  it. Never opens the translation alone. Resolves `false` when the user cancelled. */
  const chooseAgain = ({ folder, main_file, disk_original, use_existing_pdf }: ProjectMeta) => {
    if (!folder || !disk_original) return undefined;
    return async () => {
      const picked = await pickTexFile();
      if (!picked) return false;
      if (samePath(`${folder}/${main_file}`, picked)) throw "choose_again_self";
      const shared = commonFolder(folder, parentFolder(picked));
      if (!shared) throw "choose_again_far";
      const inside = relativeIn(shared, folder);
      await openFolderChoice(shared, {
        translation: inside ? `${inside}/${main_file}` : main_file,
        original: relativeIn(shared, picked),
        use_existing_pdf: use_existing_pdf ?? false,
      });
      return true;
    };
  };
  const startProject = () => {
    setNewFromPaper(false);
    setScreen("newProject");
  };
  const libraryEmpty = papers.status === "done" && papers.value.length === 0;

  const panelBody = () => {
    switch (shell.panel) {
      case "library":
        return (
          <LibraryPanel
            papers={papers}
            selected={docId}
            onSelect={(id) => {
              openPaper(id);
              picked();
            }}
            onAdd={() => {
              // A screen in the main area: the panel would cover its form.
              closePanel();
              if (shell.mode !== "read") setMode("read");
              setAdding(true);
            }}
            adding={adding}
            projects={projects}
            project={reading ? null : project.projectId}
            onProject={(id) => {
              openProject(id);
              picked();
            }}
            onNewProject={() => {
              closePanel();
              startProject();
            }}
            onOpenTex={() => {
              closePanel();
              return openTex();
            }}
            onOpenFolder={() => {
              closePanel();
              return openFolder();
            }}
            onRenamePaper={(id, title) =>
              renamePaper(id, title).then(() => {
                reloadPapers();
                reloadOverview();
              })
            }
            onRenameProject={(id, name) =>
              renameProject(id, name).then(() => setProjectsVersion((n) => n + 1))
            }
            onDeletePaper={removePaper}
            onDeleteProject={removeProject}
            xliff={XLIFF}
            onXliffRead={(id) => {
              reloadPapers();
              if (id === docId) {
                reloadView();
                reloadOverview();
              }
            }}
          />
        );
      case "contents":
        return (
          <ContentsPanel
            overview={docId ? paperOverviewState : undefined}
            section={sectionId}
            running={translating && progress?.docId === docId ? progress.sectionId : null}
            onSection={(id) => {
              setAdding(false);
              // Sections are places in the text.
              chooseReadView("text");
              setChosenSection(id);
              setFocus(null);
              picked();
            }}
          />
        );
      case "files":
        return projectId ? (
          <ProjectFiles
            key={projectId}
            tree={tree}
            open={project.open}
            file={project.file}
            dirty={openFile.dirty}
            outline={fileOutline}
            cursorLine={headingLine}
            onGoto={(line, index) => {
              if (!project.file) return;
              goto(project.file, line);
              void showSection(index);
              picked();
            }}
            {...fileActions(projectId)}
            onOpen={(path) => {
              fileActions(projectId).onOpen(path);
              picked();
            }}
          />
        ) : (
          <p className="muted">{t("write.noProject")}</p>
        );
      case "search":
        return (
          <SearchPanel
            search={searchLibrary}
            memory={recallSearch}
            onMemory={rememberSearch}
            onOpen={(hit) => {
              openHit(hit);
              picked();
            }}
          />
        );
      case "glossary":
        return (
          <GlossaryPanel
            glossary={glossary}
            at={reading && docId && sectionId && !screen ? { docId, sectionId } : null}
            onOpenSettings={() => {
              closePanel();
              setScreen("settings");
            }}
          />
        );
      case "setAside":
        return docId ? (
          <SetAsidePanel
            entries={asides}
            onReuse={(entry) => {
              // The block is picked in the text, which the panel would cover.
              closePanel();
              startReuse(entry);
            }}
            onDrop={dropAside}
          />
        ) : (
          <p className="muted">{t("main.pickPaper")}</p>
        );
    }
  };

  return (
    <div className={fit === "narrow" ? "app narrow" : "app"}>
      <TopBar
        title={title}
        mode={shell.mode}
        onMode={setMode}
        panel={shell.panel}
        panelOpen={shell.panelOpen}
        onPanel={(id) => update(railClick(shell, id))}
        badges={{ setAside: asideCount, glossary: glossary.pending }}
        onTogglePanel={togglePanel}
        settingsOpen={screen === "settings"}
        onSettings={() => setScreen((s) => (s === "settings" ? null : "settings"))}
        layout={layout}
        onLayout={chooseLayout}
        narrow={fit === "narrow"}
        paneNames={paneNames}
        onSwap={reading && !readingPdf ? swap : undefined}
        view={viewSwitch}
        tag={pdfTag}
        actions={actions}
        windowActions={windowActions}
      />
      <UpdateNotice updates={updates} />
      <div className="workspace">
        {shell.panelOpen && (
          <SidePanel
            title={t(PANEL_TITLE[shell.panel])}
            tools={
              shell.panel === "glossary" && glossary.pending > 0 ? (
                <span className="side-meta">{t("glossary.pending", { count: glossary.pending })}</span>
              ) : undefined
            }
            width={shell.panelWidth}
            onWidth={(px) => update({ panelWidth: clampPanelWidth(px) })}
            onClose={closePanel}
          >
            {panelBody()}
          </SidePanel>
        )}
        <main className="reader">
          {screen === "settings" && (
            <Settings
              api={{
                load: llmSettings,
                setModel,
                setReviewModel,
                listModels,
                checkModel,
                setOllamaUrl,
                setKey: setApiKey,
                deleteKey: deleteApiKey,
                loadTex: texSettings,
                rediscoverTex,
                setCompileTimeout,
                agentConnection,
              }}
            >
              <LanguageSection />
              <ThemeSection />
              <ZoomSection />
              <EditorSection />
              <UpdateSection updates={updates} api={UPDATE_API} />
            </Settings>
          )}
          {screen === "newProject" && (
            <NewProject
              key={newFromPaper ? "paper" : "empty"}
              paper={openPaperInfo}
              fromPaper={newFromPaper}
              onCreate={newProject}
              onCreateFromPaper={newProjectFromPaper}
              onCreateFromSource={newProjectFromSource}
              onCreateFromPdf={newProjectFromPdf}
              onCreateTexFile={newTexFile}
              onOpenTex={askTex}
              untranslated={Math.max(0, unitsTotal - unitsDone)}
              onTranslateFirst={(make) => void translateThenExport(make)}
              onDone={(meta, file) => {
                setProjectsVersion((n) => n + 1);
                // A translated PDF is made to be read; its LaTeX is one click away there.
                if (meta.original_pdf && meta.source_doc === docId) {
                  setScreen(null);
                  if (!reading) setMode("read");
                  chooseReadView("pdf");
                } else {
                  openProject(meta.id, file ?? meta.main_file);
                }
              }}
            />
          )}
          {screen === "openFolder" && folder && (
            <OpenFolder
              key={folder.path}
              scan={folder.scan}
              onOpen={(choice) => openFolderChoice(folder.path, choice)}
              onCancel={() => setScreen(null)}
            />
          )}
          {!reading && !screen && !project.projectId && (
            <Blank
              icon="tex"
              title={t("write.noProject")}
              text={t("write.noProjectHint")}
              action={
                <>
                  <button type="button" className="btn" onClick={startProject}>
                    {t("write.firstProject")}
                  </button>
                  <button
                    type="button"
                    className="btn ghost"
                    onClick={() => {
                      setTexError(null);
                      openTex().catch((e: unknown) => setTexError(texErrorText(t, String(e))));
                    }}
                  >
                    {t("write.openTex")}
                  </button>
                  <button
                    type="button"
                    className="btn ghost"
                    onClick={() => {
                      setTexError(null);
                      openFolder().catch((e: unknown) => setTexError(texErrorText(t, String(e))));
                    }}
                  >
                    {t("projects.openFolder")}
                  </button>
                  {texError && (
                    <p className="error" role="alert">
                      {texError}
                    </p>
                  )}
                </>
              }
            />
          )}
          {!reading && !screen && projectId && (
            <WritePanes
              layout={layout}
              split={shell.split.write}
              onSplit={(pct) => update({ split: { ...shell.split, write: clampSplit(pct) } })}
              sync={synctexReady && project.file ? { toPdf, toSource: () => toSource() } : undefined}
              lead={<FileChip path={project.file} dirty={openFile.dirty} />}
              left={
                <EditorPane
                  projectId={projectId}
                  path={project.file}
                  file={openFile}
                  readOnly={openReadOnly}
                  tree={knownTree?.projectId === projectId ? knownTree.entries : NO_ENTRIES}
                  gotoLine={gotoLine}
                  onCompile={compile.compile}
                  marks={errorLines}
                  onCursor={(line) => {
                    cursorLine.current = line;
                    markHeading(line);
                  }}
                  visual={writeView === "visual"}
                  onLine={(line) => {
                    chooseWriteView("code");
                    if (project.file) goto(project.file, line);
                  }}
                />
              }
              right={
                projectMeta ? (
                  <PdfPane
                    key={projectMeta.id}
                    api={PDF_PANE_API}
                    project={projectMeta}
                    compile={compile}
                    onEngine={(engine) =>
                      void setProjectEngine(projectMeta.id, engine).then(() =>
                        setProjectsVersion((n) => n + 1),
                      )
                    }
                    auto={autoCompile}
                    onAuto={(on) => {
                      localStorage.setItem(AUTO_COMPILE_KEY, on ? "1" : "0");
                      setAutoCompile(on);
                    }}
                    onOpenAt={openAt}
                    onSettings={() => setScreen("settings")}
                    onChooseAgain={chooseAgain(projectMeta)}
                    viewing={viewingPath}
                    onBack={() => setViewing(null)}
                    syncTarget={syncTarget}
                    onPick={synctexReady ? toSource : undefined}
                    pointRef={pdfPoint}
                    wide={layout === "right"}
                    onWide={(wide) => chooseLayout(wide ? "right" : "both")}
                    narrow={fit === "narrow"}
                    note={syncNote}
                    originalJump={originalJump}
                    onJumpMissed={onJumpMissed}
                    originalTarget={originalTarget}
                    onOriginalShown={onOriginalShown}
                    onReadEdits={
                      projectMeta.original_pdf && projectMeta.source_doc
                        ? async (overwrite) => {
                            // The edits in the editor go first.
                            if (!(await openFile.save())) throw "not_saved";
                            return readOverlayEdits(projectMeta.id, overwrite);
                          }
                        : undefined
                    }
                  />
                ) : null
              }
            />
          )}
          {reading && adding && (
            <AddPaper
              importers={{ arxiv: importArxiv, doi: importDoi, pdf: importPdf, pickPdf }}
              onImported={imported}
              onOpen={openPaper}
            />
          )}
          {reading && !screen && docId === null && (
            libraryEmpty ? (
              <Blank
                icon="library"
                title={t("main.welcome")}
                text={t("main.welcomeHint")}
                action={
                  <button type="button" className="btn solid" onClick={() => setAdding(true)}>
                    {t("main.firstPaper")}
                  </button>
                }
              />
            ) : (
              <Blank icon="read" title={t("main.nonePicked")} text={t("main.pickPaper")} />
            )
          )}
          {reading &&
            !readingPdf &&
            !screen &&
            docId !== null &&
            (overview.status === "loading" || view.status === "loading") && <ReaderSkeleton />}
          {reading &&
            !screen &&
            askOverwrite &&
            askOverwrite.docId === docId &&
            askOverwrite.sectionId === sectionId && (
              <OverwriteBar
                edited={edited}
                onKeep={() => translate({ retranslate: true, overwriteHuman: false })}
                onReplace={() => translate({ retranslate: true, overwriteHuman: true })}
                onCancel={() => setAskOverwrite(null)}
              />
            )}
          {reading && !screen && runError !== undefined && (
            <div className="notice" role="alert">
              <p>{translateError(runError, t)}</p>
              {needsSettings(runError) && (
                <button type="button" className="tbtn" onClick={() => setScreen("settings")}>
                  {t("translate.openSettings")}
                </button>
              )}
            </div>
          )}
          {reading && !screen && progress?.running && progress.waitUntil !== undefined && (
            <WaitNote until={progress.waitUntil} />
          )}
          {reading && !screen && slow && progress?.waitUntil === undefined && (
            <div className="notice" role="status">
              <p>{t("translate.slow")}</p>
            </div>
          )}
          {reading && shownReusing && (
            <div className="notice" role="status">
              <p>{t("aside.pick")}</p>
              <button type="button" className="tbtn ghost" onClick={() => setReusing(null)}>
                {t("aside.pickCancel")}
              </button>
            </div>
          )}
          {reading && !screen && view.status === "failed" && (
            <p className="muted center">{view.message}</p>
          )}
          {readingPdf && !screen && docId !== null && projects.status !== "loading" && (
            <PaperPdf
              api={READ_PDF_API}
              docId={docId}
              project={pdfProject}
              status={runStatus}
              running={Boolean(shownRun?.running)}
              // The Layout menu says the same, by side: `left` is whichever pane is on the left.
              view={
                layout === "both"
                  ? "both"
                  : (layout === "left") === (side === "left")
                    ? "translated"
                    : "original"
              }
              onView={(choice) =>
                chooseLayout(
                  choice === "both"
                    ? "both"
                    : (choice === "translated") === (side === "left")
                      ? "left"
                      : "right",
                )
              }
              narrow={fit === "narrow"}
              onExport={() => {
                setNewFromPaper(true);
                setScreen("newProject");
              }}
              onOpenProject={(meta) => openProject(meta.id, meta.main_file)}
            />
          )}
          {reading && !readingPdf && !screen && view.status === "done" && view.value && (
            <Reader
              key={view.value.section_id}
              view={view.value}
              loadAsset={loadAsset}
              focus={focus ?? undefined}
              summary={sections.find((s) => s.id === sectionId)}
              translationSide={side}
              layout={layout}
              split={shell.split.read}
              onSplit={(pct) => update({ split: { ...shell.split, read: clampSplit(pct) } })}
              onSwap={swap}
              progress={shownProgress}
              editing={shownEditing}
              onEdit={editAt}
              labelMode={docId ? savedLabelMode(docId) : undefined}
              onKeepLabel={switchLabel}
              labelError={labelError}
              onSave={(text) => editing && save(editing, text, editing.replaces)}
              onCancelEdit={() => setEditing(null)}
              picking={shownReusing !== null}
              onPick={pick}
              question={
                askReuse && shownReusing && askReuse.sectionId === sectionId
                  ? {
                      blockId: askReuse.blockId,
                      message: t("aside.replaceHuman"),
                      onReplace: () => openReuse(shownReusing.entry, askReuse),
                      onCancel: () => setAskReuse(null),
                    }
                  : undefined
              }
              onConfirmReplace={() =>
                editing && editing.conflict !== null && save(editing, lastSaved.current, editing.conflict)
              }
            />
          )}
        </main>
      </div>
      {quickOpen && (
        <QuickOpen
          sources={quickSources}
          current={quickCurrent}
          loadTree={projectTree}
          onOpen={openQuick}
          onClose={closeQuick}
        />
      )}
    </div>
  );
}
