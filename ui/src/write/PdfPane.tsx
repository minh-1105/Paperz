import { useCallback, useEffect, useRef, useState, type RefObject } from "react";
import { useTranslation } from "react-i18next";
import type { Engine, PdfSpot, ProjectMeta, ReadEdits } from "../api/generated";
import { Tooltip } from "../components/ui/tooltip-clean";
import { Blank } from "../shell/Blank";
import { Icon } from "../shell/icons";
import { useDismiss } from "../shell/useDismiss";
import { useAsync, type AsyncState } from "../useAsync";
import { CompileLog } from "./CompileLog";
import { useLogShown } from "./logShown";
import { texErrorText } from "./NewProject";
import { useOverlayEdits } from "./overlayEdits";
import { PdfToolbar, type PdfTools, type ToolStatus } from "./PdfToolbar";
import { PdfView, type PagePoint, type PdfJump } from "./PdfView";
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
  /** The same for a zip of the project's sources with the PDF. */
  saveZip: (projectId: string, name: string) => Promise<boolean>;
  /** The PDF already in a folder project's folder, or `null`. */
  existing: (projectId: string) => Promise<Uint8Array | null>;
  /** Writes the last good PDF into the project's folder; resolves its path there. */
  saveToFolder: (projectId: string) => Promise<string>;
  /** Builds a pair's original again; rejects like `original`, or with `cancelled`. */
  rebuildOriginal: (projectId: string) => Promise<Uint8Array>;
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
  /** The window is too narrow for two PDFs: side by side shows the translation. */
  narrow?: boolean;
  /** For a project in a paper's own layout: saves what the user changed in `main.tex` as the
   *  paper's translations (units in `overwrite` replace ones changed in PaperZ since). */
  onReadEdits?: (overwrite: string[]) => Promise<ReadEdits>;
  /** For a pair whose original is gone: asks for it again; resolves `true` once the pair is
   *  opened with the new choice. */
  onChooseAgain?: () => Promise<boolean>;
  /** For a pair: the section to go to in the original, what to do when its bookmarks lack
   *  it, and a SyncTeX place to show in it. */
  originalJump?: PdfJump | null;
  onJumpMissed?: () => void;
  originalTarget?: { spot: PdfSpot; seq: number } | null;
  /** Told whether the original is on screen in this pane. Must not change between renders. */
  onOriginalShown?: (shown: boolean) => void;
}

/** Write mode's right pane: compile controls, the compiled PDF (the last good one stays after
 *  a failed compile), the log, or a project image or PDF. A folder project shows the PDF its
 *  folder has until the first compile. A project in a paper's own layout, or with an original
 *  on disk, can show the original too. Give it the project's id as `key`: its view is per project. */
export function PdfPane(props: Props) {
  const { t } = useTranslation();
  const { api, project, compile, viewing } = props;
  const [preview] = useAsync(
    () => api.preview(project.id),
    `preview:${project.id}:${compile.previewVersion}`,
  );
  const useExisting = project.use_existing_pdf === true;
  const [existing] = useAsync(
    () => (useExisting ? api.existing(project.id) : Promise.resolve(null)),
    `existing:${project.id}:${useExisting}`,
  );
  const [tex] = useAsync(api.texFound, "tex");
  const comparable = Boolean(project.original_pdf);
  const [view, setView] = useState<PdfChoice>(() =>
    comparable ? loadPdfChoice(project.id) : "translated",
  );
  // Asked for once it is first looked at, then kept: making it can take a compile.
  const [wanted, setWanted] = useState(view !== "translated");
  const [attempt, setAttempt] = useState(0);
  const pair = project.disk_original;
  const [loaded] = useAsync<Uint8Array | null>(
    () => (wanted ? api.original(project.id) : Promise.resolve(null)),
    `original:${project.id}:${pair?.tex ?? ""}:${wanted ? attempt : "no"}`,
  );
  // A rebuild of the original, which then stands for what was loaded from the same files.
  const [rebuilt, setRebuilt] = useState<{ tex: string; state: AsyncState<Uint8Array> } | null>(null);
  const current = rebuilt && rebuilt.tex === pair?.tex ? rebuilt : null;
  const original: AsyncState<Uint8Array | null> = current?.state ?? loaded;
  const rebuild = () => {
    const tex = pair?.tex ?? "";
    // An answer for an original chosen before leaves the newer one's state alone.
    const answer = (next: typeof rebuilt) =>
      setRebuilt((now) => (now?.tex === tex ? next : now));
    setRebuilt({ tex, state: { status: "loading" } });
    api.rebuildOriginal(project.id).then(
      (value) => answer({ tex, state: { status: "done", value } }),
      (e: unknown) => {
        // A newer request for the original stopped this one; that one answers.
        if (String(e) === "cancelled") answer(current);
        else answer({ tex, state: { status: "failed", message: String(e) } });
      },
    );
  };
  const reloadOriginal = () => {
    setRebuilt(null);
    setAttempt((n) => n + 1);
  };
  const choose = (next: PdfChoice) => {
    // A pair's original is checked again each time it comes into view: it may have changed.
    // Not while it is being loaded, made or rebuilt: a new request would stop that build.
    const again = pair && wanted && view === "translated" && next !== "translated";
    if (again && original.status !== "loading") reloadOriginal();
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
  // The file last written into the project's folder, and the compile it came from.
  const [saved, setSaved] = useState<{ name: string; result: unknown } | null>(null);
  const { run } = compile;
  const result = run.status === "done" ? run.result : run.status === "running" ? run.last : null;
  const noTex = (run.status === "error" && run.code === "no_tex") ||
    (run.status === "idle" && tex.status === "done" && !tex.value);
  const bytes = preview.status === "done" ? preview.value : null;
  // The folder's own PDF, only while there is no preview.
  const found = preview.status === "done" && preview.value === null && existing.status === "done"
    ? existing.value
    : null;
  const shown = bytes ?? found;
  const shownView = props.narrow && view === "both" ? "translated" : view;

  const showsOriginal = comparable && !viewing && shownView !== "translated";
  const { onOriginalShown } = props;
  useEffect(() => {
    onOriginalShown?.(showsOriginal);
    return () => onOriginalShown?.(false);
  }, [showsOriginal, onOriginalShown]);

  const log = useLogShown(result);
  const edits = useOverlayEdits(comparable ? props.onReadEdits : undefined, props.onOpenAt);
  const save = (kind: SaveKind) => {
    setSaveError(null);
    setSaved(null);
    if (kind === "folder") {
      api.saveToFolder(project.id).then(
        (path) => setSaved({ name: path.slice(path.lastIndexOf("/") + 1), result }),
        (e: unknown) => {
          const code = String(e);
          setSaveError(code === "not_found" ? t("save.toFolderNothing") : texErrorText(t, code));
        },
      );
      return;
    }
    const saving = kind === "pdf"
      ? api.savePdf(project.id, `${project.name}.pdf`)
      : api.saveZip(project.id, `${project.name}.zip`);
    saving.catch((e: unknown) =>
      setSaveError(t(kind === "pdf" ? "compile.saveFailed" : "compile.saveZipFailed", { message: String(e) })),
    );
  };

  const chooseAgain = props.onChooseAgain && (() => {
    setSaveError(null);
    props.onChooseAgain?.().then(
      (chosen) => {
        if (chosen) reloadOriginal();
      },
      (e: unknown) => setSaveError(texErrorText(t, String(e))),
    );
  });

  const empty = preview.status !== "loading" && !noTex && (
    <Blank icon="tex" title={run.status === "idle" ? t("compile.never") : t("compile.noPdfYet")} />
  );
  const sync = { target: props.syncTarget, onPick: props.onPick, pointRef: props.pointRef };

  if (viewing) {
    const back = (
      <Tooltip content={t("compile.backToPdf")} side="bottom">
        <button type="button" className="ibtn" aria-label={t("compile.backToPdf")} onClick={props.onBack}>
          <Icon name="back" />
        </button>
      </Tooltip>
    );
    return (
      <div className="pdf-pane">
        <FileView
          api={api}
          projectId={project.id}
          path={viewing}
          tools={{ start: back, status: { kind: "info", text: t("compile.viewing", { name: viewing }), shown: true } }}
        />
      </div>
    );
  }

  const tools: PdfTools = {
    start: (
      <Tooltip content={t("compile.compile")} shortcut="Ctrl+Enter" side="bottom">
        <button
          type="button"
          className="ibtn compile-btn"
          aria-label={t("compile.compile")}
          onClick={compile.compile}
          aria-busy={run.status === "running"}
        >
          <Icon name="play" />
        </button>
      </Tooltip>
    ),
    extras: [
      {
        id: "engine",
        fold: 2,
        node: (
          <select
            className="input narrow"
            aria-label={t("compile.engine")}
            title={t("compile.engine")}
            value={project.engine}
            onChange={(e) => props.onEngine(e.target.value as Engine)}
          >
            {ENGINES.map((e) => (
              <option key={e} value={e}>
                {ENGINE_LABEL[e]}
              </option>
            ))}
          </select>
        ),
      },
    ],
    buttons: [
      {
        id: "auto",
        icon: "auto",
        label: t("compile.auto"),
        pressed: props.auto,
        onClick: () => props.onAuto(!props.auto),
        fold: 3,
      },
      ...(edits.button ? [edits.button] : []),
      ...(pair && shownView !== "translated"
        ? [
            {
              id: "rebuild",
              icon: "exportAgain" as const,
              label: t("compare.rebuildOriginal"),
              disabled: original.status === "loading",
              onClick: rebuild,
              fold: 5 as const,
            },
          ]
        : []),
    ],
    status: compileStatus(run, bytes !== null, t),
    end: (
      <>
        <Tooltip content={t("compile.log")} side="bottom">
          <button
            type="button"
            className="ibtn"
            aria-label={t("compile.log")}
            aria-pressed={result !== null && log.shown}
            disabled={result === null}
            onClick={log.toggle}
          >
            <Icon name="log" />
          </button>
        </Tooltip>
        <SaveMenu
          hasPdf={bytes !== null}
          folder={
            project.folder
              ? { ready: run.status === "done" && run.result.status === "success" && run.result.preview }
              : null
          }
          onSave={save}
        />
      </>
    ),
    below: (
      <>
        <StatusLine run={run} noTex={noTex} onSettings={props.onSettings} />
        {props.note && (
          <p className="compile-status" role="status">
            {props.note}
          </p>
        )}
        {found && shownView !== "original" && (
          <p className="compile-status" role="status">
            {t("pdf.existing")}
          </p>
        )}
        {saved && saved.result === result && run.status === "done" && (
          <p className="compile-status" role="status">
            {t("save.toFolderDone", { name: saved.name })}
          </p>
        )}
        {saveError && (
          <p className="notice" role="alert">
            {saveError}
          </p>
        )}
        {edits.below}
      </>
    ),
    fold: { source: 4, zoom: 4 },
  };

  return (
    <div className="pdf-pane">
      <div className="pdf-body">
        {comparable ? (
          <PdfViews
            view={shownView}
            onView={choose}
            narrow={props.narrow}
            translated={shown}
            empty={empty}
            original={original}
            onRetry={reloadOriginal}
            pageLinked={!pair}
            onChooseAgain={chooseAgain}
            originalJump={props.originalJump}
            onJumpMissed={props.onJumpMissed}
            originalTarget={props.originalTarget}
            wide={props.wide}
            onWide={props.onWide}
            tools={tools}
            {...sync}
          />
        ) : (
          <PdfView bytes={shown} empty={empty} tools={tools} {...sync} />
        )}
      </div>
      {result && log.shown && <CompileLog result={result} onOpen={props.onOpenAt} />}
    </div>
  );
}

type SaveKind = "pdf" | "zip" | "folder";
/** A folder project: whether its last compile made a PDF to write into the folder. */
type FolderSave = { ready: boolean } | null;

/** Save: the PDF alone, the project as a zip with its sources and the PDF, or for a folder
 *  project the PDF into its folder. */
function SaveMenu({
  hasPdf,
  folder,
  onSave,
}: {
  hasPdf: boolean;
  folder: FolderSave;
  onSave: (kind: SaveKind) => void;
}) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const area = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const close = useCallback(() => {
    setOpen(false);
    button.current?.focus();
  }, []);
  const pick = (kind: SaveKind) => {
    setOpen(false);
    onSave(kind);
  };
  return (
    <div className="menu-wrap" ref={area}>
      <Tooltip content={t("compile.saveMenu")} side="bottom">
        <button
          ref={button}
          type="button"
          className="ibtn"
          aria-label={t("compile.saveMenu")}
          aria-haspopup="menu"
          aria-expanded={open}
          onClick={() => setOpen((o) => !o)}
        >
          <Icon name="download" />
        </button>
      </Tooltip>
      {open && (
        <SaveItems hasPdf={hasPdf} folder={folder} onPick={pick} onClose={close} area={area} />
      )}
    </div>
  );
}

function SaveItems({
  hasPdf,
  folder,
  onPick,
  onClose,
  area,
}: {
  hasPdf: boolean;
  folder: FolderSave;
  onPick: (kind: SaveKind) => void;
  onClose: () => void;
  area: RefObject<HTMLDivElement | null>;
}) {
  const { t } = useTranslation();
  useDismiss(area, onClose);
  return (
    <div className="menu" role="menu" aria-label={t("compile.saveMenu")}>
      <button type="button" role="menuitem" disabled={!hasPdf} autoFocus={hasPdf} onClick={() => onPick("pdf")}>
        <Icon name="download" />
        {t("compile.savePdf")}
      </button>
      <button type="button" role="menuitem" autoFocus={!hasPdf} onClick={() => onPick("zip")}>
        <Icon name="zip" />
        {t("compile.saveZip")}
      </button>
      {folder && (
        <button type="button" role="menuitem" disabled={!folder.ready} onClick={() => onPick("folder")}>
          <Icon name="folder" />
          {t("save.toFolder")}
        </button>
      )}
    </div>
  );
}

/** A compile that is running or ended, as the toolbar's status mark. */
function compileStatus(
  run: Compile["run"],
  hasPdf: boolean,
  t: ReturnType<typeof useTranslation>["t"],
): ToolStatus | undefined {
  if (run.status === "running") return { kind: "running", text: t("compile.compiling") };
  if (run.status !== "done") return undefined;
  const { status, millis } = run.result;
  const seconds = (millis / 1000).toFixed(1);
  if (status === "success") return { kind: "ok", text: t("compile.success", { seconds }) };
  const text = status === "timed_out" ? t("compile.timedOut", { seconds }) : t("compile.failed", { seconds });
  return {
    kind: status === "timed_out" ? "timedOut" : "failed",
    text: hasPdf ? `${text} ${t("compile.keptPdf")}` : text,
  };
}

/** What needs the user: no TeX on this machine, or a compile that could not start. */
function StatusLine({
  run,
  noTex,
  onSettings,
}: {
  run: Compile["run"];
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
  return null;
}

/** A project image or PDF, under a toolbar with the way back. */
function FileView({
  api,
  projectId,
  path,
  tools,
}: {
  api: PdfPaneApi;
  projectId: string;
  path: string;
  tools: PdfTools;
}) {
  const { t } = useTranslation();
  const [bytes] = useAsync(() => api.readBytes(projectId, path), `bytes:${projectId}/${path}`);
  if (bytes.status === "done" && previewKind(path) === "pdf") {
    return (
      <div className="pdf-body">
        <PdfView bytes={bytes.value} tools={tools} />
      </div>
    );
  }
  return (
    <>
      <PdfToolbar label={t("toolbar.pdf")} start={tools.start} buttons={[]} status={tools.status} />
      {bytes.status === "failed" && (
        <p className="notice" role="alert">
          {t("compile.fileFailed", { message: bytes.message })}
        </p>
      )}
      {bytes.status === "done" && (
        <div className="pdf-body">
          <ImageView bytes={bytes.value} path={path} />
        </div>
      )}
    </>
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
