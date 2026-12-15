import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { Engine, ExportLanguage, FromPaper, ProjectMeta } from "../api/generated";

const ENGINES: { engine: Engine; label: string }[] = [
  { engine: "xe_latex", label: "newProject.xelatex" },
  { engine: "pdf_latex", label: "newProject.pdflatex" },
  { engine: "lua_latex", label: "newProject.lualatex" },
];

const LANGUAGES: { language: ExportLanguage; label: string }[] = [
  { language: "translated", label: "newProject.vietnamese" },
  { language: "bilingual", label: "newProject.bilingual" },
  { language: "original", label: "newProject.english" },
];

interface Props {
  /** The paper open in read mode, offered as a start; `null` when none is open. */
  paper: { docId: string; title: string } | null;
  /** Start from the paper (the "Tạo bản LaTeX" button) rather than an empty project. */
  fromPaper?: boolean;
  onCreate: (name: string, engine: Engine) => Promise<ProjectMeta>;
  onCreateFromPaper: (docId: string, name: string, language: ExportLanguage) => Promise<FromPaper>;
  /** The project exists: open it. */
  onDone: (meta: ProjectMeta) => void;
}

/** A new LaTeX project, empty or made from the open paper. Opens in the main area (no
 *  modal); Escape closes it (App). */
export function NewProject({ paper, fromPaper = false, onCreate, onCreateFromPaper, onDone }: Props) {
  const { t } = useTranslation();
  const [start, setStart] = useState<"empty" | "paper">(paper && fromPaper ? "paper" : "empty");
  const [name, setName] = useState("");
  const [engine, setEngine] = useState<Engine>("xe_latex");
  const [language, setLanguage] = useState<ExportLanguage>("translated");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const usePaper = start === "paper" && paper !== null;
  // From a paper, an empty name takes the paper's title.
  const ready = usePaper || name.trim() !== "";

  const create = () => {
    if (busy || !ready) return;
    setBusy(true);
    setError(null);
    const made = usePaper
      ? onCreateFromPaper(paper.docId, name.trim(), language).then((r) => r.project)
      : onCreate(name.trim(), engine);
    made.then(onDone, (e: unknown) => {
      setBusy(false);
      setError(String(e));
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
            onChange={(e) => setLanguage(e.target.value as ExportLanguage)}
          >
            {LANGUAGES.map((l) => (
              <option key={l.language} value={l.language}>
                {t(l.label)}
              </option>
            ))}
          </select>
          <p className="hint">{t("newProject.languageHint")}</p>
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
        {busy && usePaper ? t("newProject.making") : t("newProject.create")}
      </button>
      {error && (
        <p className="error" role="alert">
          {t("newProject.failed", { message: error })}
        </p>
      )}
    </div>
  );
}
