import { useState } from "react";
import { type TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import type {
  Engine,
  ExportLanguage,
  FromPaper,
  FromPdf,
  FromSource,
  LabelMode,
  OpenedTex,
  ProjectMeta,
} from "../api/generated";
import { pickNewTexFile } from "../api/commands";
import { LABEL_MODES, saveLabelMode, savedLabelMode } from "../read/labelMode";
import { Icon } from "../shell/icons";

const ENGINES: { engine: Engine; label: string }[] = [
  { engine: "xe_latex", label: "newProject.xelatex" },
  { engine: "pdf_latex", label: "newProject.pdflatex" },
  { engine: "lua_latex", label: "newProject.lualatex" },
];

/** How a project is made from a paper: in its own source (`layout`), or regenerated. */
type PaperChoice = ExportLanguage | "layout";

const LANGUAGES: { language: ExportLanguage; label: string }[] = [
  { language: "translated", label: "newProject.vietnamese" },
  { language: "bilingual", label: "newProject.bilingual" },
  { language: "original", label: "newProject.english" },
];

interface Props {
  /** The paper open in read mode, offered as a start; `null` when none is open. */
  paper: { docId: string; title: string; latex?: boolean; pdf?: boolean } | null;
  /** Start from the paper (the "Tạo bản LaTeX" button) rather than an empty project. */
  fromPaper?: boolean;
  onCreate: (name: string, engine: Engine) => Promise<ProjectMeta>;
  onCreateFromPaper: (docId: string, name: string, language: ExportLanguage) => Promise<FromPaper>;
  /** In the paper's own LaTeX source; only offered when `paper.latex`. */
  onCreateFromSource?: (docId: string, name: string, labels: LabelMode) => Promise<FromSource>;
  /** Over the pages of the paper's PDF; only offered when `paper.pdf`. */
  onCreateFromPdf?: (docId: string, name: string, labels: LabelMode) => Promise<FromPdf>;
  /** Writes a new `.tex` at a path on the machine and opens it; without it an empty project
   *  can only be made in the library. */
  onCreateTexFile?: (path: string, engine: Engine) => Promise<OpenedTex>;
  /** Asks for a `.tex` on the machine and opens it; `null` when none was picked. */
  onOpenTex?: () => Promise<OpenedTex | null>;
  /** The project exists: open it, at `file` when given (else its main file). */
  onDone: (meta: ProjectMeta, file?: string) => void;
  /** Units of the open paper without a translation yet. */
  untranslated?: number;
  /** Translate those first, then call `make` for the project; the form's work ends here.
   *  Without it the option is not offered. */
  onTranslateFirst?: (make: () => Promise<ProjectMeta>) => void;
}

/** A new LaTeX project, empty or made from the open paper. Opens in the main area (no
 *  modal); Escape closes it (App). */
export function NewProject({
  paper,
  fromPaper = false,
  onCreate,
  onCreateFromPaper,
  onCreateFromSource,
  onCreateFromPdf,
  onCreateTexFile,
  onOpenTex,
  onDone,
  untranslated = 0,
  onTranslateFirst,
}: Props) {
  const { t } = useTranslation();
  const [start, setStart] = useState<"empty" | "paper">(paper && fromPaper ? "paper" : "empty");
  const [name, setName] = useState("");
  const [engine, setEngine] = useState<Engine>("xe_latex");
  /** Where an empty project's files go: the library, or a `.tex` on the machine. */
  const [where, setWhere] = useState<"library" | "disk">("library");
  const fromSource = Boolean(paper?.latex && onCreateFromSource);
  const fromPdf = Boolean(paper?.pdf && onCreateFromPdf);
  const layoutOffered = fromSource || fromPdf;
  const [language, setLanguage] = useState<PaperChoice>(layoutOffered ? "layout" : "translated");
  const [labels, setLabels] = useState<LabelMode>(() =>
    paper ? savedLabelMode(paper.docId) : "place",
  );
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const usePaper = start === "paper" && paper !== null;
  const onDisk = !usePaper && where === "disk" && onCreateTexFile !== undefined;
  // From a paper, an empty name takes the paper's title; a file on the machine is named in
  // the save dialog.
  const ready = usePaper || onDisk || name.trim() !== "";

  // Translating first only helps a project that shows translations.
  const firstOffered =
    usePaper && language !== "original" && untranslated > 0 && onTranslateFirst !== undefined;
  const [translateFirst, setTranslateFirst] = useState(savedTranslateFirst);

  const fail = (e: unknown) => {
    setBusy(false);
    setError(texErrorText(t, String(e)));
  };
  const opened = (r: OpenedTex | null) => {
    if (r) onDone(r.project, r.file);
    else setBusy(false);
  };
  const openExisting = () => {
    if (busy || !onOpenTex) return;
    setBusy(true);
    setError(null);
    onOpenTex().then(opened, fail);
  };
  const create = () => {
    if (busy || !ready) return;
    const trimmed = name.trim();
    if (onDisk) {
      setBusy(true);
      setError(null);
      pickNewTexFile(`${trimmed || "main"}.tex`)
        .then((path) => (path ? onCreateTexFile(path, engine) : null))
        .then(opened, fail);
      return;
    }
    const make = (): Promise<ProjectMeta> =>
      !usePaper
        ? onCreate(trimmed, engine)
        : language === "layout" && fromSource && onCreateFromSource
          ? onCreateFromSource(paper.docId, trimmed, labels).then((r) => r.project)
          : language === "layout" && fromPdf && onCreateFromPdf
            ? onCreateFromPdf(paper.docId, trimmed, labels).then((r) => r.project)
            : onCreateFromPaper(paper.docId, trimmed, language === "layout" ? "translated" : language).then(
              (r) => r.project,
            );
    if (firstOffered && translateFirst) {
      onTranslateFirst(make);
      return;
    }
    setBusy(true);
    setError(null);
    make().then(onDone, (e: unknown) => {
      setBusy(false);
      setError(projectErrorText(t, String(e)));
    });
  };

  return (
    <div className="panel">
      <h1>{t("newProject.title")}</h1>
      {paper && (
        <fieldset className="choice">
          <legend className="field-label">{t("newProject.start")}</legend>
          <label>
            <input
              type="radio"
              name="project-start"
              checked={!usePaper}
              disabled={busy}
              onChange={() => setStart("empty")}
            />
            {t("newProject.empty")}
          </label>
          <label>
            <input
              type="radio"
              name="project-start"
              checked={usePaper}
              disabled={busy}
              onChange={() => setStart("paper")}
            />
            {t("newProject.fromPaper", { title: paper.title })}
          </label>
        </fieldset>
      )}
      <section>
        <label className="field-label" htmlFor="project-name">
          {t(onDisk ? "newProject.fileName" : "newProject.name")}
        </label>
        <input
          id="project-name"
          className="input"
          value={name}
          placeholder={usePaper ? paper.title : onDisk ? "main" : undefined}
          disabled={busy}
          onChange={(e) => setName(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && create()}
          autoFocus
        />
      </section>
      {usePaper ? (
        <section>
          <label className="field-label" htmlFor="project-language">
            {t("newProject.language")}
          </label>
          <select
            id="project-language"
            className="tsel"
            value={language}
            disabled={busy}
            onChange={(e) => setLanguage(e.target.value as PaperChoice)}
          >
            {layoutOffered && <option value="layout">{t("newProject.layout")}</option>}
            {LANGUAGES.map((l) => (
              <option key={l.language} value={l.language}>
                {t(l.label)}
              </option>
            ))}
          </select>
          <p className="hint">
            {language !== "layout"
              ? t("newProject.languageHint")
              : fromSource
                ? t("newProject.layoutHint")
                : t("newProject.layoutPdfHint")}
          </p>
          {language === "layout" && (
            <>
              <label className="field-label" htmlFor="project-labels">
                {t("newProject.labels.title")}
              </label>
              <select
                id="project-labels"
                className="tsel"
                value={labels}
                disabled={busy}
                onChange={(e) => {
                  const mode = e.target.value as LabelMode;
                  setLabels(mode);
                  saveLabelMode(paper.docId, mode);
                }}
              >
                {LABEL_MODES.map((mode) => (
                  <option key={mode} value={mode}>
                    {t(`newProject.labels.${mode}`)}
                  </option>
                ))}
              </select>
              <p className="hint">{t(`newProject.labels.${labels}Hint`)}</p>
            </>
          )}
        </section>
      ) : (
        <section>
          {onCreateTexFile && (
            <fieldset className="choice">
              <legend className="field-label">{t("newProject.where")}</legend>
              <label>
                <input
                  type="radio"
                  name="project-where"
                  checked={where === "library"}
                  disabled={busy}
                  onChange={() => setWhere("library")}
                />
                {t("newProject.inLibrary")}
              </label>
              <label>
                <input
                  type="radio"
                  name="project-where"
                  checked={where === "disk"}
                  disabled={busy}
                  onChange={() => setWhere("disk")}
                />
                {t("newProject.onDisk")}
              </label>
              {where === "disk" && <p className="hint">{t("newProject.onDiskHint")}</p>}
            </fieldset>
          )}
          <label className="field-label" htmlFor="project-engine">
            {t("newProject.engine")}
          </label>
          <select
            id="project-engine"
            className="tsel"
            value={engine}
            disabled={busy}
            onChange={(e) => setEngine(e.target.value as Engine)}
          >
            {ENGINES.map((e) => (
              <option key={e.engine} value={e.engine}>
                {t(e.label)}
              </option>
            ))}
          </select>
          <p className="hint">{t("newProject.engineHint")}</p>
        </section>
      )}
      {firstOffered && (
        <section>
          <label className="check">
            <input
              type="checkbox"
              checked={translateFirst}
              disabled={busy}
              onChange={(e) => {
                setTranslateFirst(e.target.checked);
                saveTranslateFirst(e.target.checked);
              }}
            />
            {t("newProject.translateFirst", { count: untranslated })}
          </label>
          <p className="hint">{t("newProject.translateFirstHint")}</p>
        </section>
      )}
      <button type="button" className="btn solid" disabled={busy || !ready} onClick={create}>
        {busy && usePaper
          ? language === "layout"
            ? t(fromSource ? "newProject.makingLayout" : "newProject.makingLayoutPdf")
            : t("newProject.making")
          : onDisk
            ? t("newProject.createFile")
            : t("newProject.create")}
      </button>
      {onOpenTex && !usePaper && (
        <p className="hint">
          <button type="button" className="tbtn ghost" disabled={busy} onClick={openExisting}>
            <Icon name="folder" size={14} />
            {t("newProject.openTex")}
          </button>
        </p>
      )}
      {error && (
        <p className="error" role="alert">
          {error}
        </p>
      )}
    </div>
  );
}

/** What a failed `new_project_from_*` call means, for the user. */
/** Why a `.tex` on the machine could not be opened or made. */
export function texErrorText(t: TFunction, code: string): string {
  // Not from Rust: a folder scan that found no main file.
  if (code === "no_tex") return t("openFolder.none");
  if (code === "exists") return t("newProject.texExists");
  if (code === "not_found") return t("newProject.texMissing");
  if (code === "invalid_path") return t("newProject.texInLibrary");
  return projectErrorText(t, code);
}

export function projectErrorText(t: TFunction, code: string): string {
  if (code === "read_only") return t("save.readOnly");
  if (code === "choose_again_far") return t("compare.chooseAgainFar");
  if (code === "choose_again_self") return t("compare.chooseAgainSelf");
  if (code === "not_latex") return t("newProject.notLatex");
  if (code === "not_pdf") return t("newProject.notPdf");
  if (code === "no_layout") return t("newProject.noLayout");
  if (code === "pdf_parser_missing") return t("add.noPdfParser");
  if (code.startsWith("refused:")) return t("newProject.refused", { where: code.slice("refused:".length) });
  return t("newProject.failed", { message: code });
}

const TRANSLATE_FIRST = "paperz.translateFirst";

/** Whether "translate what is missing first" was ticked last time; off until it is, since it
 *  calls the model, which may cost money. */
function savedTranslateFirst(): boolean {
  try {
    return localStorage.getItem(TRANSLATE_FIRST) === "1";
  } catch {
    return false;
  }
}

function saveTranslateFirst(on: boolean): void {
  try {
    localStorage.setItem(TRANSLATE_FIRST, on ? "1" : "0");
  } catch {
    // Storage may be off; the choice then lasts for this form only.
  }
}
