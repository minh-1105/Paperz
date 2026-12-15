// A figure of a paper in the reader: an image as it is, a PDF figure drawn with pdf.js
// (decision D10), and a box with its name for what cannot be shown.
import { createContext, useContext, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useAsync } from "../useAsync";
import { loadPdf } from "../write/pdfjs";

export type AssetLoader = (asset: string) => Promise<Uint8Array>;

/** How the reader gets a figure's bytes; none means figures show as boxes. */
export const AssetContext = createContext<AssetLoader | null>(null);

/** `load` with each answer kept, so both panes of a row fetch a figure once. A failed
 *  fetch is forgotten, so it is tried again next time. */
export function cachedLoader(load: AssetLoader): AssetLoader {
  const cache = new Map<string, Promise<Uint8Array>>();
  return (asset) => {
    let bytes = cache.get(asset);
    if (!bytes) {
      bytes = load(asset);
      bytes.catch(() => cache.delete(asset));
      cache.set(asset, bytes);
    }
    return bytes;
  };
}

export type FigureKind = "image" | "pdf" | "postscript";

const IMAGE_TYPES: Record<string, string> = {
  png: "image/png",
  jpg: "image/jpeg",
  jpeg: "image/jpeg",
  gif: "image/gif",
  svg: "image/svg+xml",
  webp: "image/webp",
};

function extension(asset: string): string {
  const dot = asset.lastIndexOf(".");
  return dot < 0 ? "" : asset.slice(dot + 1).toLowerCase();
}

/** By extension, as `core::assets::media_type` does. */
export function figureKind(asset: string): FigureKind {
  const ext = extension(asset);
  if (ext === "pdf") return "pdf";
  if (ext === "eps" || ext === "ps") return "postscript";
  return "image";
}

export function FigureView({ asset }: { asset?: string | null }) {
  const load = useContext(AssetContext);
  if (!asset || !load) return <FigureBox />;
  if (figureKind(asset) === "postscript") return <FigureBox asset={asset} reason="postscript" />;
  return <LoadedFigure asset={asset} load={load} />;
}

/** A number per loader, so a new loader (a new import) fetches again. */
const loaderIds = new WeakMap<AssetLoader, number>();
let nextLoaderId = 0;

function loaderId(load: AssetLoader): number {
  let id = loaderIds.get(load);
  if (id === undefined) {
    id = nextLoaderId++;
    loaderIds.set(load, id);
  }
  return id;
}

function LoadedFigure({ asset, load }: { asset: string; load: AssetLoader }) {
  const [bytes] = useAsync(() => load(asset), `${loaderId(load)}:${asset}`);
  if (bytes.status === "loading") return <FigureBox asset={asset} reason="loading" />;
  if (bytes.status === "failed") return <FigureBox asset={asset} reason="missing" />;
  return figureKind(asset) === "pdf" ? (
    <PdfFigure bytes={bytes.value} asset={asset} />
  ) : (
    <ImageFigure bytes={bytes.value} asset={asset} />
  );
}

/** Stands in for a figure: its name, and why it is not drawn. */
function FigureBox({
  asset,
  reason,
}: {
  asset?: string;
  reason?: "loading" | "missing" | "postscript" | "broken";
}) {
  const { t } = useTranslation();
  return (
    <div className="figure-box" aria-busy={reason === "loading" || undefined}>
      {t("reader.figure")}
      {asset && <span className="figure-name">{asset}</span>}
      {reason && reason !== "loading" && (
        <span className="figure-why">{t(`reader.figureWhy.${reason}`)}</span>
      )}
    </div>
  );
}

function ImageFigure({ bytes, asset }: { bytes: Uint8Array; asset: string }) {
  const img = useRef<HTMLImageElement>(null);
  const [broken, setBroken] = useState(false);
  useEffect(() => {
    const blob = new Blob([bytes as Uint8Array<ArrayBuffer>], {
      type: IMAGE_TYPES[extension(asset)] ?? "",
    });
    const url = URL.createObjectURL(blob);
    if (img.current) img.current.src = url;
    return () => URL.revokeObjectURL(url);
  }, [bytes, asset]);
  if (broken) return <FigureBox asset={asset} reason="broken" />;
  return <img ref={img} className="figure-image" alt={asset} onError={() => setBroken(true)} />;
}

/** The first page of a PDF figure, as wide as the pane. */
function PdfFigure({ bytes, asset }: { bytes: Uint8Array; asset: string }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [broken, setBroken] = useState(false);
  useEffect(() => {
    let live = true;
    let cancel = () => {};
    let destroy = () => {};
    loadPdf(bytes)
      .then(async (doc) => {
        destroy = doc.destroy;
        if (!live) return doc.destroy();
        const page = await doc.page(1);
        const target = canvas.current;
        if (!live || !target) return;
        const width = target.parentElement?.clientWidth || page.width;
        const run = page.render(target, width / page.width);
        cancel = run.cancel;
        await run.done;
      })
      .catch(() => live && setBroken(true));
    return () => {
      live = false;
      cancel();
      destroy();
    };
  }, [bytes]);
  if (broken) return <FigureBox asset={asset} reason="broken" />;
  return <canvas ref={canvas} className="figure-pdf" role="img" aria-label={asset} />;
}
