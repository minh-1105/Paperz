// The one place that talks to pdf.js; components use this small interface, which tests mock.
import { GlobalWorkerOptions, getDocument, type PDFDocumentProxy } from "pdfjs-dist";
import workerUrl from "pdfjs-dist/build/pdf.worker.min.mjs?url";

GlobalWorkerOptions.workerSrc = workerUrl;

/** Where a link or outline entry leads inside the PDF, as pdf.js gives it: a named
 *  destination or an explicit one. Turned into a page and height by `PdfDoc.resolve`. */
export type PdfDest = string | unknown[];

/** A link on a page: its box at zoom 1 in CSS pixels from the page's top left, and either a
 *  web address or a place in the same PDF. */
export interface PdfLink {
  x: number;
  y: number;
  width: number;
  height: number;
  url?: string;
  dest?: PdfDest;
}

/** A place in the PDF: the page, and how far down it the destination starts at zoom 1, in CSS
 *  pixels (`null` when it names the page only). */
export interface PdfTarget {
  page: number;
  top: number | null;
}

/** One entry of the PDF's outline (its bookmarks), with the entries under it. */
export interface PdfOutlineItem {
  title: string;
  dest?: PdfDest | null;
  url?: string | null;
  items: PdfOutlineItem[];
}

export interface PdfPage {
  /** Size at zoom 1, in CSS pixels. */
  width: number;
  height: number;
  /** Draws the page at `scale` into `canvas`, sharp on high-density screens. */
  render: (canvas: HTMLCanvasElement, scale: number) => { done: Promise<void>; cancel: () => void };
  /** The page's links; none when its annotations cannot be read. */
  links: () => Promise<PdfLink[]>;
}

export interface PdfDoc {
  pageCount: number;
  page: (n: number) => Promise<PdfPage>;
  /** The outline (bookmarks); empty when the PDF has none. */
  outline: () => Promise<PdfOutlineItem[]>;
  /** The place `dest` leads to; `null` when it leads nowhere in this PDF. */
  resolve: (dest: PdfDest) => Promise<PdfTarget | null>;
  destroy: () => void;
}

interface LinkAnnotation {
  subtype?: string;
  rect?: number[];
  url?: string;
  dest?: PdfDest | null;
}

interface RawOutline {
  title: string;
  dest: PdfDest | null;
  url: string | null;
  items: RawOutline[];
}

const toOutline = (items: RawOutline[]): PdfOutlineItem[] =>
  items.map((i) => ({ title: i.title, dest: i.dest, url: i.url, items: toOutline(i.items) }));

/** How far down the page an explicit destination starts, in PDF units from the bottom (the
 *  kinds that give one: XYZ, FitH, FitBH, FitR). */
function destTop(dest: unknown[]): number | null {
  const kind = (dest[1] as { name?: string } | undefined)?.name;
  const at = kind === "XYZ" ? dest[3] : kind === "FitH" || kind === "FitBH" ? dest[2] : kind === "FitR" ? dest[5] : null;
  return typeof at === "number" ? at : null;
}

/** Opens a PDF from its bytes (copied: pdf.js takes over the buffer it is given). */
export async function loadPdf(bytes: Uint8Array): Promise<PdfDoc> {
  const task = getDocument({ data: bytes.slice() });
  const doc: PDFDocumentProxy = await task.promise;
  return {
    pageCount: doc.numPages,
    page: async (n) => {
      const page = await doc.getPage(n);
      const base = page.getViewport({ scale: 1 });
      return {
        width: base.width,
        height: base.height,
        render: (canvas, scale) => {
          const ratio = window.devicePixelRatio || 1;
          const viewport = page.getViewport({ scale: scale * ratio });
          // Drawn aside and copied in at once: until then the canvas keeps its last drawing,
          // stretched to its new size, instead of going blank.
          const aside = document.createElement("canvas");
          aside.width = Math.floor(viewport.width);
          aside.height = Math.floor(viewport.height);
          const task = page.render({ canvas: aside, viewport });
          let cancelled = false;
          return {
            done: task.promise.then(
              () => {
                if (cancelled) return;
                canvas.width = aside.width;
                canvas.height = aside.height;
                canvas.getContext("2d")?.drawImage(aside, 0, 0);
              },
              (e: unknown) => {
                // A render stopped for a newer one is not an error.
                if ((e as { name?: string }).name !== "RenderingCancelledException") throw e;
              },
            ),
            cancel: () => {
              cancelled = true;
              task.cancel();
            },
          };
        },
        links: async () => {
          const annotations = (await page.getAnnotations({ intent: "display" }).catch(() => [])) as LinkAnnotation[];
          const links: PdfLink[] = [];
          for (const a of annotations) {
            if (a.subtype !== "Link" || !a.rect || a.rect.length < 4 || (!a.url && !a.dest)) continue;
            const [ax = 0, ay = 0, bx = 0, by = 0] = a.rect;
            const [x1 = 0, y1 = 0] = base.convertToViewportPoint(ax, ay) as number[];
            const [x2 = 0, y2 = 0] = base.convertToViewportPoint(bx, by) as number[];
            links.push({
              x: Math.min(x1, x2),
              y: Math.min(y1, y2),
              width: Math.abs(x2 - x1),
              height: Math.abs(y2 - y1),
              ...(a.url ? { url: a.url } : { dest: a.dest ?? undefined }),
            });
          }
          return links;
        },
      };
    },
    outline: async () => {
      const items = (await doc.getOutline().catch(() => null)) as RawOutline[] | null;
      return items ? toOutline(items) : [];
    },
    resolve: async (dest) => {
      try {
        const explicit = typeof dest === "string" ? await doc.getDestination(dest) : dest;
        if (!Array.isArray(explicit) || explicit.length === 0) return null;
        const ref: unknown = explicit[0];
        const index =
          typeof ref === "number" ? ref : await doc.getPageIndex(ref as Parameters<typeof doc.getPageIndex>[0]);
        if (index < 0 || index >= doc.numPages) return null;
        const top = destTop(explicit);
        if (top === null) return { page: index + 1, top: null };
        const viewport = (await doc.getPage(index + 1)).getViewport({ scale: 1 });
        const [, y = 0] = viewport.convertToViewportPoint(0, top) as number[];
        return { page: index + 1, top: Math.max(0, y) };
      } catch {
        return null;
      }
    },
    destroy: () => void task.destroy(),
  };
}
