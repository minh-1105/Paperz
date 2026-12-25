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

/** What the PDF view reads: a project's PDFs, and the PDF a paper was imported from. */
export type PaperPdfApi = Pick<PdfPaneApi, "preview" | "original"> & {
  /** The paper's own PDF, `null` for a paper from LaTeX source. */
  paper: (docId: string) => Promise<Uint8Array | null>;
};

interface Props {
  api: PaperPdfApi;
  docId: string;
  /** The project holding the PDFs; `null` when the paper has none yet. */
  project: ProjectMeta | null;
  view: PdfChoice;
  onView: (view: PdfChoice) => void;
  /** Makes the translated PDF, again if there is one. */
  onExport: () => void;
  onOpenProject: (project: ProjectMeta) => void;
  /** How the translation of the whole paper is going, or how it ended. */
  status?: string;
  /** The whole paper is being translated now. */
  running?: boolean;
  /** The window is too narrow for both PDFs. */
  narrow?: boolean;
}

/** Read mode's PDF view: the paper's own PDF beside the translated one. Before there is a
 *  translated PDF, a paper read from a PDF still shows its own. */
export function PaperPdf({ project, ...rest }: Props) {
  if (!project) return <OwnPdf key={rest.docId} {...rest} />;
  return <Pdfs key={project.id} project={project} {...rest} />;
}

/** No translated PDF yet: the paper's own PDF if it has one, with the way to make the other. */
function OwnPdf({
  api,
  docId,
  view,
  onView,
  onExport,
  status,
  running,
  narrow,
}: Omit<Props, "project">) {
  const { t } = useTranslation();
  const [attempt, setAttempt] = useState(0);
  const [own] = useAsync(() => api.paper(docId), `paper:${docId}:${attempt}`);
  const noPdf = (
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
  if (own.status === "loading") return null;
  if (own.status === "done" && own.value === null) return noPdf;
  return (
    <div className="pdf-pane">
      <div className="pdf-body">
        <PdfViews
          view={view}
          onView={onView}
          translated={null}
          empty={noPdf}
          original={own}
          onRetry={() => setAttempt((n) => n + 1)}
          narrow={narrow}
          tools={{
            status: status ? { kind: running ? "running" : "info", text: status, shown: true } : undefined,
          }}
        />
      </div>
    </div>
  );
}

function Pdfs({
  api,
  project,
  view,
  onView,
  onExport,
  onOpenProject,
  status,
  running,
  narrow,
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
  return (
    <div className="pdf-pane">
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
          narrow={narrow}
          tools={{
            buttons: [
              {
                id: "again",
                icon: "exportAgain",
                label: t("compare.again"),
                onClick: onExport,
                fold: 5,
              },
              {
                id: "open",
                icon: "openProject",
                label: t("compare.openProject"),
                onClick: () => onOpenProject(project),
                fold: 4,
              },
            ],
            status: status
              ? { kind: running ? "running" : "info", text: status, shown: true }
              : { kind: "info", text: t("compare.made", { time: made }) },
          }}
        />
      </div>
    </div>
  );
}
