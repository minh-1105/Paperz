// Typed wrappers over the app's Tauri commands (src-tauri/src/commands.rs).
import { invoke } from "@tauri-apps/api/core";
import type { PaperOverview, PaperSummary, SectionView } from "./generated";

export function listPapers(): Promise<PaperSummary[]> {
  return invoke("list_papers");
}

export function paperOverview(docId: string): Promise<PaperOverview> {
  return invoke("paper_overview", { docId });
}

export function sectionView(docId: string, sectionId: string): Promise<SectionView> {
  return invoke("section_view", { docId, sectionId });
}
