import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { ProjectMeta } from "../api/generated";
import { Blank } from "../shell/Blank";
import { useAsync } from "../useAsync";
import type { PdfPaneApi } from "../write/PdfPane";
import type { PdfChoice } from "../write/pdfPlace";
import { PdfViews } from "../write/PdfViews";

/** The newest project of paper `docId` in the paper's own layout, which has both PDFs. */
export function comparableProject(projects: ProjectMeta[], docId: string): ProjectMeta | null {
  const own = projects.filter((p) => p.source_doc === docId && p.original_pdf);
  return own.reduce<ProjectMeta | null>(
    (newest, p) => (newest && newest.created_at >= p.created_at ? newest : p),
    null,
  );
}

interface Props {
  api: Pick<PdfPaneApi, "preview" | "original">;
  /** The project holding the PDFs; `null` when the paper has none yet. */
  project: ProjectMeta | null;
  view: PdfChoice;
  onView: (view: PdfChoice) => void;
  /** Makes the translated PDF, again if there is one. */
  onExport: () => void;
  onOpenProject: (project: ProjectMeta) => void;
  /** How the translation of the whole paper is going, or how it ended. */
  status?: string;
}

/** Read mode's PDF view: the paper's own PDF beside the translated one. */
export function PaperPdf({ project, onExport, status, ...rest }: Props) {
  const { t } = useTranslation();
  if (!project) {
    return (
      <Blank
        icon="read"
        title={t("compare.noPdf")}
        text={status ?? t("compare.noPdfHint")}
        action={
          <button type="button" className="btn solid" onClick={onExport}>
            {t("translate.makeLatex")}
          </button>
        }
      />
    );
  }
  return <Pdfs key={project.id} project={project} onExport={onExport} status={status} {...rest} />;
}

function Pdfs({
  api,
  project,
  view,
  onView,
  onExport,
  onOpenProject,
  status,
}: Props & { project: ProjectMeta }) {
  const { t, i18n } = useTranslation();
  const [translated] = useAsync(() => api.preview(project.id), `preview:${project.id}`);
  const [attempt, setAttempt] = useState(0);
  const [original] = useAsync<Uint8Array | null>(
    () => api.original(project.id),
    `original:${project.id}:${attempt}`,
  );
  const made = new Date(project.created_at).toLocaleString(i18n.language, {
    dateStyle: "short",
    timeStyle: "short",
  });
  const open = (
    <button type="button" className="mini" onClick={() => onOpenProject(project)}>
      {t("compare.openProject")}
    </button>
  );
  return (
    <div className="pdf-pane">
      <div className="pane-tools">
        <span className="pane-note" role="status">
          {status ?? t("compare.made", { time: made })}
        </span>
        <span className="spacer" />
        <button type="button" className="mini" onClick={onExport}>
          {t("compare.again")}
        </button>
        {open}
      </div>
      <div className="pdf-body">
        <PdfViews
          view={view}
          onView={onView}
          translated={translated.status === "done" ? translated.value : null}
          empty={
            translated.status !== "loading" && (
              <Blank icon="tex" title={t("compile.noPdfYet")} text={t("compare.notCompiled")} />
            )
          }
          original={original}
          onRetry={() => setAttempt((n) => n + 1)}
        />
      </div>
    </div>
  );
}
