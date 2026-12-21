/** Places in a scrolled PDF as page and part of a page, so two PDFs with other page sizes or
 *  zooms can be set to the same one; and the PDF pane's view, remembered per project. */

export interface PdfPlace {
  page: number;
  /** How far down the page the top of the view is, 0–1 (below 0 in the gap above it). */
  y: number;
  /** Sideways scroll as a part of the whole width. */
  x: number;
}

const pagesOf = (el: HTMLElement) => [...el.querySelectorAll<HTMLElement>("[data-page]")];

/** The place at the top of the scrolled box `el`; `null` before it has pages. */
export function placeOf(el: HTMLElement): PdfPlace | null {
  const pages = pagesOf(el);
  const page = pages.find((p) => p.offsetTop + p.offsetHeight > el.scrollTop) ?? pages.at(-1);
  if (!page) return null;
  return {
    page: Number(page.dataset.page),
    y: page.offsetHeight > 0 ? (el.scrollTop - page.offsetTop) / page.offsetHeight : 0,
    x: el.scrollWidth > 0 ? el.scrollLeft / el.scrollWidth : 0,
  };
}

/** Scrolls `el` to `place`; past the last page, to the end. */
export function scrollToPlace(el: HTMLElement, place: PdfPlace): void {
  const pages = pagesOf(el);
  if (pages.length === 0) return;
  const page = pages.find((p) => Number(p.dataset.page) === place.page);
  el.scrollTop = page ? page.offsetTop + place.y * page.offsetHeight : el.scrollHeight;
  el.scrollLeft = place.x * el.scrollWidth;
}

/** What the PDF pane shows for a project in a paper's own layout. */
export type PdfChoice = "translated" | "original" | "both";

export const PDF_VIEW_KEY = "paperz.pdfView";

function stored(storage: Storage): Record<string, unknown> {
  try {
    const raw: unknown = JSON.parse(storage.getItem(PDF_VIEW_KEY) ?? "null");
    return typeof raw === "object" && raw !== null && !Array.isArray(raw)
      ? (raw as Record<string, unknown>)
      : {};
  } catch {
    return {};
  }
}

export function loadPdfChoice(projectId: string, storage: Storage = localStorage): PdfChoice {
  const choice = stored(storage)[projectId];
  return choice === "original" || choice === "both" ? choice : "translated";
}

export function savePdfChoice(
  projectId: string,
  choice: PdfChoice,
  storage: Storage = localStorage,
): void {
  try {
    storage.setItem(PDF_VIEW_KEY, JSON.stringify({ ...stored(storage), [projectId]: choice }));
  } catch {
    // Storage full or blocked: the choice is only not remembered.
  }
}
