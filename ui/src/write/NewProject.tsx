import { useState } from "react";
import { useTranslation } from "react-i18next";
import type {
  Engine,
  ExportLanguage,
  FromPaper,
  FromPdf,
  FromSource,
  LabelMode,
  ProjectMeta,
} from "../api/generated";
import { LABEL_MODES, saveLabelMode, savedLabelMode } from "../read/labelMode";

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
  /** The project exists: open it. */
  onDone: (meta: ProjectMeta) => void;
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
  onDone,
}: Props) {
  const { t } = useTranslation();
  const [start, setStart] = useState<"empty" | "paper">(paper && fromPaper ? "paper" : "empty");
  const [name, setName] = useState("");
  const [engine, setEngine] = useState<Engine>("xe_latex");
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
  // From a paper, an empty name takes the paper's title.
  const ready = usePaper || name.trim() !== "";

  const create = () => {
    if (busy || !ready) return;
    setBusy(true);
    setError(null);
    const made = !usePaper
      ? onCreate(name.trim(), engine)
      : language === "layout" && fromSource && onCreateFromSource
        ? onCreateFromSource(paper.docId, name.trim(), labels).then((r) => r.project)
        : language === "layout" && fromPdf && onCreateFromPdf
          ? onCreateFromPdf(paper.docId, name.trim(), labels).then((r) => r.project)
          : onCreateFromPaper(paper.docId, name.trim(), language === "layout" ? "translated" : language).then(
            (r) => r.project,
          );
    made.then(onDone, (e: unknown) => {
      setBusy(false);
      setError(errorText(String(e)));
    });
  };

  const errorText = (code: string) => {
    if (code === "not_latex") return t("newProject.notLatex");
    if (code === "not_pdf") return t("newProject.notPdf");
    if (code === "no_layout") return t("newProject.noLayout");
    if (code === "pdf_parser_missing") return t("add.noPdfParser");
    if (code.startsWith("refused:")) return t("newProject.refused", { where: code.slice("refused:".length) });
    return t("newProject.failed", { message: code });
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
          {t("newProject.name")}
        </label>
        <input
          id="project-name"
          className="input"
          value={name}
          placeholder={usePaper ? paper.title : undefined}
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
      <button type="button" className="btn solid" disabled={busy || !ready} onClick={create}>
        {busy && usePaper
          ? language === "layout"
            ? t(fromSource ? "newProject.makingLayout" : "newProject.makingLayoutPdf")
            : t("newProject.making")
          : t("newProject.create")}
      </button>
      {error && (
        <p className="error" role="alert">
          {error}
        </p>
      )}
    </div>
  );
}
