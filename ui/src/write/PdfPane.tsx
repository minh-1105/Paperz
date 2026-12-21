import { useEffect, useRef, useState, type RefObject } from "react";
import { useTranslation } from "react-i18next";
import type { Engine, PdfSpot, ProjectMeta } from "../api/generated";
import { Spinner } from "../components/ui/spinner-clean";
import { Blank } from "../shell/Blank";
import { Icon } from "../shell/icons";
import { useAsync } from "../useAsync";
import { CompileLog } from "./CompileLog";
import { PdfView, type PagePoint } from "./PdfView";
import { PdfViews } from "./PdfViews";
import { loadPdfChoice, savePdfChoice, type PdfChoice } from "./pdfPlace";
import type { Compile } from "./useCompile";

/** What the pane reads; App passes the Tauri commands. */
export interface PdfPaneApi {
  /** The last good PDF, or `null` before one. */
  preview: (projectId: string) => Promise<Uint8Array | null>;
  /** The untranslated paper; rejects with a code when there is none. */
  original: (projectId: string) => Promise<Uint8Array>;
  readBytes: (projectId: string, path: string) => Promise<Uint8Array>;
  /** Whether a TeX was found on this machine. */
  texFound: () => Promise<boolean>;
  /** Asks where to save the PDF, then saves it; resolves `false` when the user cancelled. */
  savePdf: (projectId: string, name: string) => Promise<boolean>;
}

const IMAGE_TYPES: Record<string, string> = {
  png: "image/png",
  jpg: "image/jpeg",
  jpeg: "image/jpeg",
  gif: "image/gif",
  webp: "image/webp",
  bmp: "image/bmp",
  svg: "image/svg+xml",
};

/** How a project file shows in this pane: an image, a PDF, or not here (text, for the editor). */
export function previewKind(path: string): "image" | "pdf" | null {
  const ext = path.slice(path.lastIndexOf(".") + 1).toLowerCase();
  if (ext === "pdf") return "pdf";
  return ext in IMAGE_TYPES ? "image" : null;
}

const ENGINES: Engine[] = ["xe_latex", "pdf_latex", "lua_latex"];
const ENGINE_LABEL: Record<Engine, string> = {
  xe_latex: "XeLaTeX",
  pdf_latex: "pdfLaTeX",
  lua_latex: "LuaLaTeX",
};

interface Props {
  api: PdfPaneApi;
  project: ProjectMeta;
  compile: Compile;
  onEngine: (engine: Engine) => void;
  auto: boolean;
  onAuto: (on: boolean) => void;
  /** Opens a project file at a line (from the log). */
  onOpenAt: (file: string, line: number) => void;
  onSettings: () => void;
  /** A project image or PDF picked in Files, shown instead of the compiled PDF. */
  viewing: string | null;
  onBack: () => void;
  /** SyncTeX: the place to show in the compiled PDF. */
  syncTarget?: { spot: PdfSpot; seq: number } | null;
  /** SyncTeX: a double-click on the compiled PDF. */
  onPick?: (point: PagePoint) => void;
  /** SyncTeX: reads the visible point of the compiled PDF. */
  pointRef?: RefObject<(() => PagePoint | null) | null>;
  /** The source is hidden and the PDF has the whole width. */
  wide?: boolean;
  onWide?: (wide: boolean) => void;
  /** A short message about the last jump (nothing found there, say). */
  note?: string | null;
}

/** Write mode's right pane: compile controls, the compiled PDF (the last good one stays after
 *  a failed compile), the log, or a project image or PDF. A project in a paper's own layout
 *  can show the original too. Give it the project's id as `key`: its view is per project. */
export function PdfPane(props: Props) {
  const { t } = useTranslation();
  const { api, project, compile, viewing } = props;
  const [preview] = useAsync(
    () => api.preview(project.id),
    `preview:${project.id}:${compile.previewVersion}`,
  );
  const [tex] = useAsync(api.texFound, "tex");
  const comparable = Boolean(project.original_pdf);
  const [view, setView] = useState<PdfChoice>(() =>
    comparable ? loadPdfChoice(project.id) : "translated",
  );
  // Asked for once it is first looked at, then kept: making it can take a compile.
  const [wanted, setWanted] = useState(view !== "translated");
  const [attempt, setAttempt] = useState(0);
  const [original] = useAsync<Uint8Array | null>(
    () => (wanted ? api.original(project.id) : Promise.resolve(null)),
    `original:${project.id}:${wanted ? attempt : "no"}`,
  );
  const choose = (next: PdfChoice) => {
    setView(next);
    if (next !== "translated") setWanted(true);
    savePdfChoice(project.id, next);
  };
  // A jump from the source goes to the translation: bring it back into view.
  const seq = props.syncTarget?.seq;
  const [seenSeq, setSeenSeq] = useState(seq);
  if (seq !== seenSeq) {
    setSeenSeq(seq);
    if (view === "original") setView("translated");
  }
  const [saveError, setSaveError] = useState<string | null>(null);
  const { run } = compile;
  const result = run.status === "done" ? run.result : run.status === "running" ? run.last : null;
  const noTex = (run.status === "error" && run.code === "no_tex") ||
    (run.status === "idle" && tex.status === "done" && !tex.value);
  const bytes = preview.status === "done" ? preview.value : null;

  const save = () => {
    setSaveError(null);
    api.savePdf(project.id, `${project.id}.pdf`).catch((e: unknown) => setSaveError(String(e)));
  };

  const empty = preview.status !== "loading" && !noTex && (
    <Blank icon="tex" title={run.status === "idle" ? t("compile.never") : t("compile.noPdfYet")} />
  );
  const sync = { target: props.syncTarget, onPick: props.onPick, pointRef: props.pointRef };

  if (viewing) {
    return (
      <div className="pdf-pane">
        <div className="pane-tools">
          <button type="button" className="mini" onClick={props.onBack}>
            <Icon name="back" /> {t("compile.backToPdf")}
          </button>
          <span className="pane-note">{t("compile.viewing", { name: viewing })}</span>
        </div>
        <FileView api={api} projectId={project.id} path={viewing} />
      </div>
    );
  }

  return (
    <div className="pdf-pane">
      <div className="pane-tools">
        <button
          type="button"
          className="btn solid compile-btn"
          title={t("compile.compileHint")}
          onClick={compile.compile}
          aria-busy={run.status === "running"}
        >
          <Icon name="play" /> {t("compile.compile")}
        </button>
        <select
          className="input narrow"
          aria-label={t("compile.engine")}
          value={project.engine}
          onChange={(e) => props.onEngine(e.target.value as Engine)}
        >
          {ENGINES.map((e) => (
            <option key={e} value={e}>
              {ENGINE_LABEL[e]}
            </option>
          ))}
        </select>
        <label className="check" title={t("compile.autoHint")}>
          <input type="checkbox" checked={props.auto} onChange={(e) => props.onAuto(e.target.checked)} />
          {t("compile.auto")}
        </label>
        <span className="spacer" />
        <button type="button" className="mini" disabled={!bytes} onClick={save}>
          <Icon name="download" /> {t("compile.save")}
        </button>
      </div>
      <StatusLine run={run} hasPdf={bytes !== null} noTex={noTex} onSettings={props.onSettings} />
      {props.note && (
        <p className="compile-status" role="status">
          {props.note}
        </p>
      )}
      {saveError && (
        <p className="notice" role="alert">
          {t("compile.saveFailed", { message: saveError })}
        </p>
      )}
      <div className="pdf-body">
        {comparable ? (
          <PdfViews
            view={view}
            onView={choose}
            translated={bytes}
            empty={empty}
            original={original}
            onRetry={() => setAttempt((n) => n + 1)}
            wide={props.wide}
            onWide={props.onWide}
            {...sync}
          />
        ) : bytes ? (
          <PdfView bytes={bytes} {...sync} />
        ) : (
          empty
        )}
      </div>
      {result && <CompileLog result={result} onOpen={props.onOpenAt} />}
    </div>
  );
}

function StatusLine({
  run,
  hasPdf,
  noTex,
  onSettings,
}: {
  run: Compile["run"];
  hasPdf: boolean;
  noTex: boolean;
  onSettings: () => void;
}) {
  const { t } = useTranslation();
  if (noTex) {
    return (
      <div className="notice" role="alert">
        <p>{t("compile.noTex")}</p>
        <button type="button" className="mini" onClick={onSettings}>
          {t("compile.openSettings")}
        </button>
      </div>
    );
  }
  if (run.status === "running") {
    return (
      <p className="compile-status" role="status">
        <Spinner size={12} /> {t("compile.compiling")}
      </p>
    );
  }
  if (run.status === "error") {
    const code = run.code;
    const message = code === "main_missing"
      ? t("compile.mainMissing")
      : code === "not_saved"
        ? t("compile.notSaved")
        : code.startsWith("tool_missing:")
          ? t("compile.toolMissing", { program: code.slice("tool_missing:".length) })
          : code.startsWith("refused:")
            ? t("compile.refused", { where: code.slice("refused:".length) })
            : t("compile.error", { message: code });
    return (
      <p className="notice" role="alert">
        {message}
      </p>
    );
  }
  if (run.status === "done") {
    const { status, millis } = run.result;
    const seconds = (millis / 1000).toFixed(1);
    const text = status === "success"
      ? t("compile.success", { seconds })
      : status === "timed_out"
        ? t("compile.timedOut", { seconds })
        : t("compile.failed", { seconds });
    return (
      <p className={`compile-status ${status}`} role="status">
        <span className={`compile-mark ${status}`} aria-hidden /> {text}
        {status !== "success" && hasPdf && <span className="pane-note"> {t("compile.keptPdf")}</span>}
      </p>
    );
  }
  return null;
}

/** A project image or PDF. */
function FileView({ api, projectId, path }: { api: PdfPaneApi; projectId: string; path: string }) {
  const { t } = useTranslation();
  const [bytes] = useAsync(() => api.readBytes(projectId, path), `bytes:${projectId}/${path}`);
  if (bytes.status === "loading") return null;
  if (bytes.status === "failed") {
    return <p className="notice" role="alert">{t("compile.fileFailed", { message: bytes.message })}</p>;
  }
  return (
    <div className="pdf-body">
      {previewKind(path) === "pdf" ? (
        <PdfView bytes={bytes.value} />
      ) : (
        <ImageView bytes={bytes.value} path={path} />
      )}
    </div>
  );
}

function ImageView({ bytes, path }: { bytes: Uint8Array; path: string }) {
  const img = useRef<HTMLImageElement>(null);
  useEffect(() => {
    const ext = path.slice(path.lastIndexOf(".") + 1).toLowerCase();
    const url = URL.createObjectURL(
      new Blob([bytes as Uint8Array<ArrayBuffer>], { type: IMAGE_TYPES[ext] ?? "" }),
    );
    if (img.current) img.current.src = url;
    return () => URL.revokeObjectURL(url);
  }, [bytes, path]);
  return <img ref={img} className="file-image" alt={path} />;
}
