// Typed wrappers over the app's Tauri commands (src-tauri/src/commands.rs).
import { Channel, invoke } from "@tauri-apps/api/core";
import type {
  ImportSummary,
  PageProgress,
  PaperOverview,
  PaperSummary,
  SectionView,
  BlockReport,
  LlmSettings,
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
export function cancelTranslation(): Promise<void> {
  return invoke("cancel_translation");
}

/** The models, the Ollama address and which API keys are set (never the keys). */
export function llmSettings(): Promise<LlmSettings> {
  return invoke("llm_settings");
}

/** Chooses the model for `mode`, written `provider::model`. */
export function setModel(mode: TranslationMode, model: string): Promise<void> {
  return invoke("set_model", { mode, model });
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
