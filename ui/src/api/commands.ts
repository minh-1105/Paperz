// Typed wrappers over the app's Tauri commands (src-tauri/src/commands.rs).
import { Channel, invoke } from "@tauri-apps/api/core";
import type {
  ImportSummary,
  PageProgress,
  PaperOverview,
  PaperSummary,
  SectionView,
  BlockReport,
  TranslateEvent,
  TranslationMode,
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

/** Downloads a paper from arXiv. `onPages` reports pages read, for a PDF-only paper. */
export function importArxiv(
  id: string,
  onPages: (progress: PageProgress) => void,
): Promise<ImportSummary> {
  const onProgress = new Channel<PageProgress>();
  onProgress.onmessage = onPages;
  return invoke("import_arxiv", { id, onProgress });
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

/** Translates one section with the model set for `mode`. `onEvent` reports each block as it
 *  starts and finishes; finished blocks are already saved. Rejects with `model_not_set:<mode>`
 *  or `missing_key:<provider>` when a setting is missing, else with a message. */
export function translateSection(
  docId: string,
  sectionId: string,
  mode: TranslationMode,
  onEvent: (event: TranslateEvent) => void,
): Promise<BlockReport[]> {
  const channel = new Channel<TranslateEvent>();
  channel.onmessage = onEvent;
  return invoke("translate_section", { docId, sectionId, mode, onEvent: channel });
}
