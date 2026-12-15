// The one place that talks to pdf.js; components use this small interface, which tests mock.
import { GlobalWorkerOptions, getDocument, type PDFDocumentProxy } from "pdfjs-dist";
import workerUrl from "pdfjs-dist/build/pdf.worker.min.mjs?url";

GlobalWorkerOptions.workerSrc = workerUrl;

export interface PdfPage {
  /** Size at zoom 1, in CSS pixels. */
  width: number;
  height: number;
  /** Draws the page at `scale` into `canvas`, sharp on high-density screens. */
  render: (canvas: HTMLCanvasElement, scale: number) => { done: Promise<void>; cancel: () => void };
}

export interface PdfDoc {
  pageCount: number;
  page: (n: number) => Promise<PdfPage>;
  destroy: () => void;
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
          canvas.width = Math.floor(viewport.width);
          canvas.height = Math.floor(viewport.height);
          const task = page.render({ canvas, viewport });
          return {
            done: task.promise.catch((e: unknown) => {
              // A render stopped for a newer one is not an error.
              if ((e as { name?: string }).name !== "RenderingCancelledException") throw e;
            }),
            cancel: () => task.cancel(),
          };
        },
      };
    },
    destroy: () => void task.destroy(),
  };
}
