import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Icon } from "../shell/icons";
import { loadPdf, type PdfDoc, type PdfPage } from "./pdfjs";

/** Zoom levels the − and + buttons step through. */
export const ZOOM_STEPS = [0.5, 0.75, 1, 1.25, 1.5, 2, 3];
/** Room left around the page when fitting the width. */
const FIT_MARGIN = 32;

type Zoom = "fit" | number;

/** The next zoom step above (`dir` 1) or below (-1) `scale`. */
export function stepZoom(scale: number, dir: 1 | -1): number {
  const steps = dir === 1 ? ZOOM_STEPS : [...ZOOM_STEPS].reverse();
  const first = ZOOM_STEPS[0] ?? 1;
  const last = ZOOM_STEPS[ZOOM_STEPS.length - 1] ?? 1;
  return steps.find((s) => (dir === 1 ? s > scale + 0.01 : s < scale - 0.01)) ?? (dir === 1 ? last : first);
}

interface Props {
  bytes: Uint8Array;
}

/** The pages of a PDF, one canvas each, with zoom. A new `bytes` replaces the pages once it
 *  has loaded, so the old ones stay (and the scroll position with them) until then. */
export function PdfView({ bytes }: Props) {
  const { t } = useTranslation();
  const [shown, setShown] = useState<{ pages: PdfPage[] } | null>(null);
  const [error, setError] = useState<{ bytes: Uint8Array; message: string } | null>(null);
  const [zoom, setZoom] = useState<Zoom>("fit");
  const [width, setWidth] = useState(0);
  const box = useRef<HTMLDivElement>(null);
  const current = useRef<PdfDoc | null>(null);

  useEffect(() => {
    let live = true;
    loadPdf(bytes).then(
      async (doc) => {
        const pages = await Promise.all(
          Array.from({ length: doc.pageCount }, (_, i) => doc.page(i + 1)),
        );
        if (!live) {
          doc.destroy();
          return;
        }
        const old = current.current;
        current.current = doc;
        setShown({ pages });
        old?.destroy();
      },
      (e: unknown) => {
        if (live) setError({ bytes, message: String(e) });
      },
    );
    return () => {
      live = false;
    };
  }, [bytes]);

  useEffect(
    () => () => {
      current.current?.destroy();
      current.current = null;
    },
    [],
  );

  useEffect(() => {
    const el = box.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(() => setWidth(el.clientWidth));
    observer.observe(el);
    return () => observer.disconnect();
  }, []);

  const first = shown?.pages[0];
  const scale =
    zoom !== "fit" ? zoom : first && width > FIT_MARGIN ? (width - FIT_MARGIN) / first.width : 1;
  const failed = error?.bytes === bytes ? error.message : null;

  return (
    <div className="pdf-view">
      <div className="pdf-zoom" role="toolbar" aria-label={t("compile.zoom", { percent: Math.round(scale * 100) })}>
        <button type="button" className="tbtn" aria-label={t("compile.zoomOut")} title={t("compile.zoomOut")} onClick={() => setZoom(stepZoom(scale, -1))}>
          <Icon name="minus" />
        </button>
        <span className="zoom-value">{Math.round(scale * 100)}%</span>
        <button type="button" className="tbtn" aria-label={t("compile.zoomIn")} title={t("compile.zoomIn")} onClick={() => setZoom(stepZoom(scale, 1))}>
          <Icon name="plus" />
        </button>
        <button type="button" className="mini" aria-pressed={zoom === "fit"} onClick={() => setZoom("fit")}>
          {t("compile.fitWidth")}
        </button>
      </div>
      <div className="pdf-pages" ref={box}>
        {failed && (
          <p className="notice" role="alert">
            {t("compile.pdfFailed", { message: failed })}
          </p>
        )}
        {shown?.pages.map((page, i) => (
          <PageCanvas key={i} page={page} scale={scale} n={i + 1} />
        ))}
      </div>
    </div>
  );
}

function PageCanvas({ page, scale, n }: { page: PdfPage; scale: number; n: number }) {
  const { t } = useTranslation();
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    if (!canvas.current) return;
    const run = page.render(canvas.current, scale);
    run.done.catch(() => {});
    return () => run.cancel();
  }, [page, scale]);
  return (
    <canvas
      ref={canvas}
      className="pdf-page"
      role="img"
      aria-label={t("compile.page", { n })}
      style={{ width: `${page.width * scale}px`, height: `${page.height * scale}px` }}
    />
  );
}
