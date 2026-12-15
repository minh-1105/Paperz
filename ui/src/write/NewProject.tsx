import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { Engine, ProjectMeta } from "../api/generated";

const ENGINES: { engine: Engine; label: string }[] = [
  { engine: "xe_latex", label: "newProject.xelatex" },
  { engine: "pdf_latex", label: "newProject.pdflatex" },
  { engine: "lua_latex", label: "newProject.lualatex" },
];

interface Props {
  onCreate: (name: string, engine: Engine) => Promise<ProjectMeta>;
  /** The project exists: open it. */
  onDone: (meta: ProjectMeta) => void;
}

/** A new, empty LaTeX project: a name and the engine. Opens in the main area (no modal);
 *  Escape closes it (App). Starting from a paper comes later. */
export function NewProject({ onCreate, onDone }: Props) {
  const { t } = useTranslation();
  const [name, setName] = useState("");
  const [engine, setEngine] = useState<Engine>("xe_latex");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const create = () => {
    if (busy || name.trim() === "") return;
    setBusy(true);
    setError(null);
    onCreate(name.trim(), engine).then(onDone, (e: unknown) => {
      setBusy(false);
      setError(String(e));
    });
  };

  return (
    <div className="panel">
      <h1>{t("newProject.title")}</h1>
      <section>
        <label className="field-label" htmlFor="project-name">
          {t("newProject.name")}
        </label>
        <input
          id="project-name"
          className="input"
          value={name}
          disabled={busy}
          onChange={(e) => setName(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && create()}
          autoFocus
        />
      </section>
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
      <button type="button" className="btn solid" disabled={busy || name.trim() === ""} onClick={create}>
        {t("newProject.create")}
      </button>
      {error && (
        <p className="error" role="alert">
          {t("newProject.failed", { message: error })}
        </p>
      )}
    </div>
  );
}
