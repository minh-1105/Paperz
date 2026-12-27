// Typed wrappers over the app's Tauri commands (src-tauri/src/commands.rs).
import { Channel, invoke } from "@tauri-apps/api/core";
import { getVersion } from "@tauri-apps/api/app";
import { open, save } from "@tauri-apps/plugin-dialog";
import type {
  AgentConnection,
  BlockReport,
  Engine,
  ExportLanguage,
  FileEntry,
  FolderChoice,
  FolderScan,
  FromPaper,
  FromPdf,
  FromSource,
  HumanSave,
  ImportSummary,
  LabelMode,
  LlmSettings,
  PageProgress,
  PaperOverview,
  PaperSummary,
  ImportXliff,
  ReadEdits,
  PdfSpot,
  ProjectCompile,
  OpenedTex,
  ProjectMeta,
  SearchResults,
  SectionView,
  SetAside,
  SourceSpot,
  StoredTerm,
  TermInput,
  TermsReport,
  TexSettings,
  TranslateEvent,
  TranslationMode,
  UpdateInfo,
  UpdateProgress,
} from "./generated";

export function listPapers(): Promise<PaperSummary[]> {
  return invoke("list_papers");
}

export function paperOverview(docId: string): Promise<PaperOverview> {
  return invoke("paper_overview", { docId });
}

export function sectionView(docId: string, sectionId: string): Promise<SectionView> {
  return invoke("section_view", { docId, sectionId });
}

/** The bytes of a figure file of a paper. Fails with `not_found` or `too_large`. */
export async function paperAsset(docId: string, asset: string): Promise<Uint8Array> {
  return new Uint8Array(await invoke<ArrayBuffer>("paper_asset", { docId, asset }));
}

/** The PDF a paper was imported from, or `null` for a paper from LaTeX source. */
export async function paperPdf(docId: string): Promise<Uint8Array | null> {
  // Measured after the copy: Tauri may hand over a plain array of numbers instead.
  const bytes = new Uint8Array(await invoke<ArrayBuffer>("paper_pdf", { docId }));
  return bytes.length > 0 ? bytes : null;
}

/** Downloads a paper from arXiv. `onPages` reports pages read, for a PDF-only paper. */
export function importArxiv(
  id: string,
  onPages: (progress: PageProgress) => void,
): Promise<ImportSummary> {
  const onProgress = new Channel<PageProgress>();
  onProgress.onmessage = onPages;
  return invoke("import_arxiv", { id, onProgress });
}

/** Adds a paper by DOI or PMCID, from PubMed Central or arXiv. Rejects with `invalid_doi`,
 *  `doi_not_found`, `no_full_text:<url of an open copy, or empty>`, `service_unavailable:<name>`,
 *  `pdf_parser_missing`, or a message. */
export function importDoi(
  id: string,
  onPages: (progress: PageProgress) => void,
): Promise<ImportSummary> {
  const onProgress = new Channel<PageProgress>();
  onProgress.onmessage = onPages;
  return invoke("import_doi", { id, onProgress });
}

/** Reads a PDF file into the library. */
export function importPdf(
  path: string,
  onPages: (progress: PageProgress) => void,
): Promise<ImportSummary> {
  const onProgress = new Channel<PageProgress>();
  onProgress.onmessage = onPages;
  return invoke("import_pdf", { path, onProgress });
}

export interface TranslateOptions {
  /** Translate blocks that already have a machine translation again. */
  retranslate: boolean;
  /** Also replace translations the user wrote. Only after the user confirmed. */
  overwriteHuman: boolean;
}

/** Translates one section with the model set for `mode`. `onEvent` reports each block as it
 *  starts and finishes; finished blocks are already saved. Rejects with `model_not_set:<mode>`
 *  or `missing_key:<provider>` when a setting is missing, `cancelled` when stopped, else with
 *  a message. */
export function translateSection(
  docId: string,
  sectionId: string,
  mode: TranslationMode,
  options: TranslateOptions,
  onEvent: (event: TranslateEvent) => void,
): Promise<BlockReport[]> {
  const channel = new Channel<TranslateEvent>();
  channel.onmessage = onEvent;
  return invoke("translate_section", {
    docId,
    sectionId,
    mode,
    retranslate: options.retranslate,
    overwriteHuman: options.overwriteHuman,
    onEvent: channel,
  });
}

/** Stops the running translation; its promise then rejects with `cancelled`. */
/** Opens a web or mail link of a PDF in the user's browser or mail program. */
export function openLink(url: string): Promise<void> {
  return invoke("open_link", { url });
}

export function cancelTranslation(): Promise<void> {
  return invoke("cancel_translation");
}

/** The models, the Ollama address and which API keys are set (never the keys). */
export function llmSettings(): Promise<LlmSettings> {
  return invoke("llm_settings");
}

/** Chooses the model for `mode`, written `provider::model`. */
/** `null`: the translation model reviews careful translations. */
export function setReviewModel(model: string | null): Promise<void> {
  return invoke("set_review_model", { model });
}

export function setModel(mode: TranslationMode, model: string): Promise<void> {
  return invoke("set_model", { mode, model });
}

/** The names of the models a provider offers with the user's key. Rejects with a code that
 *  `settingsMessage` words, like `translateSection`. */
export function listModels(provider: string): Promise<string[]> {
  return invoke("list_models", { providerName: provider });
}

/** Asks a model (`provider::model`) for one word; no paper text is sent, no setting changes.
 *  Rejects like `listModels`. */
export function checkModel(model: string): Promise<void> {
  return invoke("check_model", { model });
}

export function setOllamaUrl(url: string): Promise<void> {
  return invoke("set_ollama_url", { url });
}

/** Stores an API key in the OS keychain. */
export function setApiKey(provider: string, key: string): Promise<void> {
  return invoke("set_api_key", { providerName: provider, key });
}

export function deleteApiKey(provider: string): Promise<void> {
  return invoke("delete_api_key", { providerName: provider });
}

export interface SaveOptions {
  /** The current human translation the user saw and chose to replace; else null. */
  replaces: string | null;
  /** A set-aside translation this text comes from; removed from the list once saved. */
  fromSetAside: number | null;
}

/** Saves a translation the user wrote. A placeholder problem, an empty text or a human
 *  translation other than `replaces` comes back as an outcome, with nothing stored. Rejects
 *  with `set_aside_not_found` when that entry is gone, else with a message. */
export function saveTranslation(
  docId: string,
  blockId: string,
  text: string,
  options: SaveOptions,
): Promise<HumanSave> {
  return invoke("save_translation", {
    docId,
    blockId,
    text,
    replaces: options.replaces,
    fromSetAside: options.fromSetAside,
  });
}

/** The translations of a paper that re-imports set aside, oldest first. */
export function setAsideList(docId: string): Promise<SetAside[]> {
  return invoke("set_aside", { docId });
}

/** A set-aside translation prepared for `blockId`, to finish in the editor. */
export function reuseDraft(docId: string, setAsideId: number, blockId: string): Promise<string> {
  return invoke("reuse_draft", { docId, setAsideId, blockId });
}

export function dropSetAside(docId: string, id: number): Promise<void> {
  return invoke("drop_set_aside", { docId, id });
}

/** Every glossary term, whatever its status. */
export function glossaryTerms(): Promise<StoredTerm[]> {
  return invoke("glossary_terms");
}

/** Adds a term the user wrote, approved at once. Rejects with `already_approved` or
 *  `invalid_term`, else with a message. */
export function addTerm(input: TermInput): Promise<StoredTerm> {
  return invoke("add_term", { input });
}

/** Approves a pending term; rejects with `already_approved` when the term has an approved
 *  entry already. */
export function approveTerm(id: number): Promise<StoredTerm> {
  return invoke("approve_term", { id });
}

export function rejectTerm(id: number): Promise<StoredTerm> {
  return invoke("reject_term", { id });
}

/** Keeps a figure label's original words (`kept`), or brings its last translation back. */
export function keepLabel(docId: string, labelId: string, kept: boolean): Promise<void> {
  return invoke("keep_label", { docId, labelId, kept });
}

export function deleteTerm(id: number): Promise<void> {
  return invoke("delete_term", { id });
}

/** Asks the Terminology agent for terms in one section; they are stored as pending.
 *  Rejects with `model_not_set:draft` or `missing_key:<provider>` like `translateSection`. */
export function proposeSectionTerms(
  docId: string,
  sectionId: string,
  onProgress: (done: number, total: number) => void,
): Promise<TermsReport> {
  const channel = new Channel<[number, number]>();
  channel.onmessage = ([done, total]) => onProgress(done, total);
  return invoke("propose_section_terms", { docId, sectionId, onProgress: channel });
}

/** Titles and blocks of the library holding every word of `query` (at most 50 hits). */
export function searchLibrary(query: string): Promise<SearchResults> {
  return invoke("search_library", { query });
}

/** How to connect Claude Desktop or Claude Code to this library through mcp-server. */
export function agentConnection(): Promise<AgentConnection> {
  return invoke("agent_connection");
}

/** What TeX the app found (looked for on the first call) and the compile timeout. */
export function texSettings(): Promise<TexSettings> {
  return invoke("tex_settings");
}

/** Looks for TeX again. */
export function rediscoverTex(): Promise<TexSettings> {
  return invoke("rediscover_tex");
}

/** Sets the compile timeout in seconds; rejects outside 10–600 s with a message. */
export function setCompileTimeout(secs: number): Promise<void> {
  return invoke("set_compile_timeout", { secs });
}

// LaTeX projects. Paths are relative to the project folder, parts separated by "/". Errors the
// user can act on come as codes: `invalid_path`, `not_found`, `exists`, `not_text`,
// `too_large`; others as messages.

export function listProjects(): Promise<ProjectMeta[]> {
  return invoke("list_projects");
}

/** Creates an empty project with a `main.tex` to start from. */
export function newProject(name: string, engine: Engine): Promise<ProjectMeta> {
  return invoke("new_project", { name, engine });
}

/** Opens the `.tex` file at `path` where it is: its folder becomes a project (the one it
 *  already is, if opened before) whose files are saved in place. Rejects `not_found`,
 *  `invalid_path` (a folder of the library). */
export function openTexFile(path: string): Promise<OpenedTex> {
  return invoke("open_tex_file", { path });
}

/** Writes a new `.tex` at `path` from the project template and opens it like `openTexFile`.
 *  Rejects `exists` rather than replace a file. */
export function newTexFile(path: string, engine: Engine): Promise<OpenedTex> {
  return invoke("new_tex_file", { path, engine });
}

/** Asks the user for a `.tex` file to open. */
export async function pickTexFile(): Promise<string | null> {
  const path = await open({ multiple: false, directory: false, filters: [{ name: "LaTeX", extensions: ["tex"] }] });
  return typeof path === "string" ? path : null;
}

/** Asks the user where to write a new `.tex` file; `name` is the suggested file name. */
export async function pickNewTexFile(name: string): Promise<string | null> {
  const path = await save({ defaultPath: name, filters: [{ name: "LaTeX", extensions: ["tex"] }] });
  if (!path) return null;
  return /\.tex$/i.test(path) ? path : `${path}.tex`;
}

/** Asks the user for a folder holding LaTeX files. */
export async function pickFolder(): Promise<string | null> {
  const path = await open({ multiple: false, directory: true });
  return typeof path === "string" ? path : null;
}

/** The LaTeX main files in the folder at `path`. Rejects `not_found`. */
export function scanFolder(path: string): Promise<FolderScan> {
  return invoke("scan_folder", { path });
}

/** Opens the chosen files of the folder at `path` as a project: the translation is edited
 *  where it is, the original is only read. Rejects `not_found`, `invalid_path`. */
export function openFolderProject(path: string, choice: FolderChoice): Promise<OpenedTex> {
  return invoke("open_folder_project", { path, choice });
}

export function projectTree(projectId: string): Promise<FileEntry[]> {
  return invoke("project_tree", { projectId });
}

export function readProjectFile(projectId: string, path: string): Promise<string> {
  return invoke("read_project_file", { projectId, path });
}

export function writeProjectFile(projectId: string, path: string, text: string): Promise<void> {
  return invoke("write_project_file", { projectId, path, text });
}

export function createProjectFile(projectId: string, path: string): Promise<void> {
  return invoke("create_project_file", { projectId, path });
}

export function createProjectDir(projectId: string, path: string): Promise<void> {
  return invoke("create_project_dir", { projectId, path });
}

export function renameProjectPath(projectId: string, from: string, to: string): Promise<void> {
  return invoke("rename_project_path", { projectId, from, to });
}

/** Gives a paper another title; an empty one changes nothing. May reject with `busy`. */
export function renamePaper(docId: string, title: string): Promise<void> {
  return invoke("rename_paper", { docId, title });
}

/** Gives a project another name; an empty one changes nothing. */
export function renameProject(projectId: string, name: string): Promise<void> {
  return invoke("rename_project", { projectId, name });
}

/** Deletes a paper with its translations; ask the user first. Rejects with `busy` while
 *  something is imported or translated. */
export function deletePaper(docId: string): Promise<void> {
  return invoke("delete_paper", { docId });
}

/** Deletes a project with all its files; ask the user first. */
export function deleteProject(projectId: string): Promise<void> {
  return invoke("delete_project", { projectId });
}

/** Deletes a file or folder; ask the user first. */
export function deleteProjectPath(projectId: string, path: string): Promise<void> {
  return invoke("delete_project_path", { projectId, path });
}

/** Makes a project from a LaTeX paper's own source with its translations written in place,
 *  compiled when TeX is installed; an empty name takes the title. Rejects `not_latex` or
 *  `refused:<file>:<line>`. Can take minutes: it compiles, and again to find bad units. */
export function newProjectFromSource(
  docId: string,
  name: string,
  labels: LabelMode,
): Promise<FromSource> {
  return invoke("new_project_from_source", { docId, name, labels });
}

/** Makes a project from a PDF paper: its own pages with the translations set where the text
 *  was, compiled when TeX is installed; an empty name takes the title. Rejects `not_pdf`,
 *  `no_layout` (import the PDF again) or `pdf_parser_missing`. Can take a minute. */
/** Saves what the user changed in the `main.tex` of a project in a paper's own layout as the
 *  paper's translations; units in `overwrite` replace translations changed in PaperZ since. */
export function readOverlayEdits(projectId: string, overwrite: string[]): Promise<ReadEdits> {
  return invoke("read_overlay_edits", { projectId, overwrite });
}

/** Saves a paper with its translations as an XLIFF 2.1 file at `dest`. */
export function exportXliff(docId: string, dest: string): Promise<void> {
  return invoke("export_xliff", { docId, dest });
}

/** Asks the user where to save an XLIFF file; `name` is the suggested file name. */
export async function pickSaveXliff(name: string): Promise<string | null> {
  const path = await save({ defaultPath: name, filters: [{ name: "XLIFF", extensions: ["xlf", "xliff"] }] });
  return path ?? null;
}

/** Asks the user for an XLIFF file to read. */
export async function pickXliff(): Promise<string | null> {
  const path = await open({ multiple: false, directory: false, filters: [{ name: "XLIFF", extensions: ["xlf", "xliff"] }] });
  return typeof path === "string" ? path : null;
}

/** Saves the targets of the XLIFF file at `source` as the paper's translations (yours); units in
 *  `overwrite` replace ones changed in PaperZ since. Rejects `other_paper`, `not_xliff`, `too_large`. */
export function importXliff(docId: string, source: string, overwrite: string[]): Promise<ImportXliff> {
  return invoke("import_xliff", { docId, source, overwrite });
}

export function newProjectFromPdf(
  docId: string,
  name: string,
  labels: LabelMode,
): Promise<FromPdf> {
  return invoke("new_project_from_pdf", { docId, name, labels });
}

/** Makes a LaTeX project from a paper and its translations; an empty name takes the title. */
export function newProjectFromPaper(
  docId: string,
  name: string,
  language: ExportLanguage,
): Promise<FromPaper> {
  return invoke("new_project_from_paper", { docId, name, language });
}

/** Copies `source` (a path on the machine) into folder `dir` of the project ("" = its root). */
export function importProjectFile(projectId: string, source: string, dir: string): Promise<FileEntry> {
  return invoke("import_project_file", { projectId, source, dir });
}

/** Asks the user for a file to copy into a project. */
export async function pickUpload(): Promise<string | null> {
  const path = await open({ multiple: false, directory: false });
  return typeof path === "string" ? path : null;
}

/** Compiles a project; rejects `no_tex`, `main_missing`, `tool_missing:<program>`,
 *  `refused:<file>:<line>` (an untrusted project failed the guard), or
 *  `cancelled` when a newer compile of the same project started. Save its files first. */
export function compileProject(projectId: string): Promise<ProjectCompile> {
  return invoke("compile_project", { projectId });
}

/** The running app's version. */
export const appVersion = (): Promise<string> => getVersion();

/** The newer release, or `null` when this is the newest. Asks GitHub. */
export function checkUpdate(): Promise<UpdateInfo | null> {
  return invoke("check_update");
}

/** Downloads the release `checkUpdate` found and checks its signature. */
export function downloadUpdate(onBytes: (progress: UpdateProgress) => void): Promise<void> {
  const onProgress = new Channel<UpdateProgress>();
  onProgress.onmessage = onBytes;
  return invoke("download_update", { onProgress });
}

/** Installs the downloaded release and restarts the app; only returns by failing. */
export function installUpdate(): Promise<void> {
  return invoke("install_update");
}

export function setProjectEngine(projectId: string, engine: Engine): Promise<ProjectMeta> {
  return invoke("set_project_engine", { projectId, engine });
}

/** The last PDF that compiled without errors, or `null` before the first one. */
export async function projectPreview(projectId: string): Promise<Uint8Array | null> {
  // Measured after the copy: Tauri may hand over a plain array of numbers instead.
  const bytes = new Uint8Array(await invoke<ArrayBuffer>("project_preview", { projectId }));
  return bytes.length > 0 ? bytes : null;
}

/** The untranslated paper of a project in its own layout, compiled first if need be. Rejects
 *  with a code (`paper_missing`, `no_tex`, `does_not_compile`, `timed_out`…) without one. */
export async function projectOriginal(projectId: string): Promise<Uint8Array> {
  return new Uint8Array(await invoke<ArrayBuffer>("project_original", { projectId }));
}

/** Builds the original on disk of a pair again, changed or not, and returns that build.
 *  Rejects with a code (`original_missing`, `original_too_large`, `no_tex`, `does_not_compile`,
 *  `timed_out`, `tool_missing:<program>`, `refused:<file>:<line>`, or `cancelled` when a newer
 *  request for the original started). */
export async function rebuildProjectOriginal(projectId: string): Promise<Uint8Array> {
  return new Uint8Array(await invoke<ArrayBuffer>("rebuild_project_original", { projectId }));
}

/** The text of the main file of a pair's original on disk. Rejects `invalid_path` (not a
 *  pair), `not_found`, `too_large`, `not_text`. */
export function readOriginalTex(projectId: string): Promise<string> {
  return invoke("read_project_original_tex", { projectId });
}

/** Where line `line` of the original's main file is in the PDF `projectOriginal` shows, or
 *  `null` when that is not known (also without TeX). Rejects `original_missing`,
 *  `no_synctex`. */
export function syncProjectOriginal(projectId: string, line: number): Promise<PdfSpot | null> {
  return invoke("sync_project_original", { projectId, line });
}

/** The PDF already beside the main file of a folder project, to show before the first
 *  compile, or `null` when the project does not show one. */
export async function projectExistingPdf(projectId: string): Promise<Uint8Array | null> {
  const bytes = new Uint8Array(await invoke<ArrayBuffer>("project_existing_pdf", { projectId }));
  return bytes.length > 0 ? bytes : null;
}

/** Writes the last good compile over `<main stem>.pdf` in the project's folder and returns
 *  that path, relative to the folder. Rejects `not_found` (nothing compiled yet),
 *  `read_only`, `invalid_path` (not a folder project). */
export function savePdfToFolder(projectId: string): Promise<string> {
  return invoke("save_pdf_to_folder", { projectId });
}

/** A project file's bytes (an image or a PDF for the preview pane). */
export async function readProjectBytes(projectId: string, path: string): Promise<Uint8Array> {
  return new Uint8Array(await invoke<ArrayBuffer>("read_project_bytes", { projectId, path }));
}

/** Saves a copy of the preview PDF at `dest`. */
export function exportProjectPdf(projectId: string, dest: string): Promise<void> {
  return invoke("export_project_pdf", { projectId, dest });
}

/** Asks the user where to save a PDF; `name` is the suggested file name. */
export async function pickSavePdf(name: string): Promise<string | null> {
  const path = await save({ defaultPath: name, filters: [{ name: "PDF", extensions: ["pdf"] }] });
  return path ?? null;
}

/** Saves the project as a zip at `dest`: its sources, and the translated PDF if there is one. */
export function exportProjectZip(projectId: string, dest: string): Promise<void> {
  return invoke("export_project_zip", { projectId, dest });
}

/** Asks the user where to save a zip; `name` is the suggested file name. */
export async function pickSaveZip(name: string): Promise<string | null> {
  const path = await save({ defaultPath: name, filters: [{ name: "ZIP", extensions: ["zip"] }] });
  return path ?? null;
}

/** Where a line of a project file is in its last compiled PDF (SyncTeX); `null` if unknown.
 *  Rejects `no_tex` or `no_synctex`. */
export function syncToPdf(projectId: string, file: string, line: number): Promise<PdfSpot | null> {
  return invoke("sync_to_pdf", { projectId, file, line });
}

/** Which project file and line made a point (PDF points from the page's top-left). */
export function syncToSource(
  projectId: string,
  page: number,
  x: number,
  y: number,
): Promise<SourceSpot | null> {
  return invoke("sync_to_source", { projectId, page, x, y });
}
