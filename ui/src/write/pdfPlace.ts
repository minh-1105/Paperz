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

/** A point of a page held under the pointer while zooming: the page, where on it (0–1
 *  of its width and height), and where in the view (pixels from the box's top left). */
export interface PdfAnchor {
  page: number;
  fx: number;
  fy: number;
  vx: number;
  vy: number;
}

/** The anchor under the pointer at `clientX`, `clientY`; `null` before there are pages. */
export function anchorAt(el: HTMLElement, clientX: number, clientY: number): PdfAnchor | null {
  const rect = el.getBoundingClientRect();
  const vx = clientX - rect.left;
  const vy = clientY - rect.top;
  const x = el.scrollLeft + vx;
  const y = el.scrollTop + vy;
  const pages = pagesOf(el);
  const page = pages.find((p) => p.offsetTop + p.offsetHeight > y) ?? pages.at(-1);
  if (!page) return null;
  const part = (at: number, size: number) => (size > 0 ? at / size : 0);
  return {
    page: Number(page.dataset.page),
    fx: part(x - page.offsetLeft, page.offsetWidth),
    fy: part(y - page.offsetTop, page.offsetHeight),
    vx,
    vy,
  };
}

/** Scrolls `el` so that `anchor`'s point of its page is back under the pointer. */
export function scrollToAnchor(el: HTMLElement, anchor: PdfAnchor): void {
  const page = pagesOf(el).find((p) => Number(p.dataset.page) === anchor.page);
  if (!page) return;
  el.scrollTop = page.offsetTop + anchor.fy * page.offsetHeight - anchor.vy;
  el.scrollLeft = page.offsetLeft + anchor.fx * page.offsetWidth - anchor.vx;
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
