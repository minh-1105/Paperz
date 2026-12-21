import { useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import type { PaperSummary, ProjectMeta } from "../api/generated";
import { Icon } from "../shell/icons";
import { ProgressMark } from "../shell/ProgressMark";
import type { AsyncState } from "../useAsync";

interface Props {
  papers: AsyncState<PaperSummary[]>;
  selected: string | null;
  onSelect: (docId: string) => void;
  onAdd: () => void;
  /** Add paper is open: the plus button shows pressed. */
  adding: boolean;
  projects: AsyncState<ProjectMeta[]>;
  /** The project open in write mode. */
  project: string | null;
  onProject: (id: string) => void;
  onNewProject: () => void;
  /** Deletes for good; asked for in the row first. */
  onDeletePaper: (docId: string) => Promise<void>;
  onDeleteProject: (id: string) => Promise<void>;
}

/** The papers in the library and the way to add one, then the LaTeX projects and the way to
 *  start one. Rendered inside a `SidePanel`. */
export function LibraryPanel({
  papers,
  selected,
  onSelect,
  onAdd,
  adding,
  projects,
  project,
  onProject,
  onNewProject,
  onDeletePaper,
  onDeleteProject,
}: Props) {
  const { t } = useTranslation();
  return (
    <>
      <LibraryTools onAdd={onAdd} adding={adding} />
      {papers.status === "failed" && (
        <p className="muted">{t("sidebar.loadFailed", { message: papers.message })}</p>
      )}
      {papers.status === "done" && papers.value.length === 0 && (
        <p className="muted">{t("sidebar.empty")}</p>
      )}
      {papers.status === "done" && (
        <ul className="side-list">
          {papers.value.map((paper) => (
            <Deletable
              key={paper.doc_id}
              name={paper.title}
              question={
                paper.translated_blocks > 0
                  ? t("sidebar.deletePaperTranslated", { count: paper.translated_blocks })
                  : t("sidebar.deletePaper")
              }
              onDelete={() => onDeletePaper(paper.doc_id)}
            >
              <button
                type="button"
                className={paper.doc_id === selected ? "side-item paper on" : "side-item paper"}
                aria-current={paper.doc_id === selected || undefined}
                title={t("sidebar.progress", {
                  done: paper.translated_blocks,
                  total: paper.translatable_blocks,
                })}
                onClick={() => onSelect(paper.doc_id)}
              >
                <span className="paper-text">
                  <span className="paper-title">{paper.title}</span>
                  {paper.authors.length > 0 && (
                    <span className="paper-meta">
                      {paper.authors.length > 1
                        ? t("sidebar.authors", {
                            first: paper.authors[0],
                            count: paper.authors.length - 1,
                          })
                        : paper.authors[0]}
                    </span>
                  )}
                </span>
                <ProgressMark done={paper.translated_blocks} total={paper.translatable_blocks} />
              </button>
            </Deletable>
          ))}
        </ul>
      )}
      <div className="sub-label with-action">
        <span>{t("projects.label")}</span>
        <button
          type="button"
          className="ibtn"
          aria-label={t("projects.new")}
          title={t("projects.new")}
          onClick={onNewProject}
        >
          <Icon name="plus" size={14} />
        </button>
      </div>
      {projects.status === "failed" && (
        <p className="muted">{t("projects.loadFailed", { message: projects.message })}</p>
      )}
      {projects.status === "done" && projects.value.length === 0 && (
        <p className="muted">{t("projects.empty")}</p>
      )}
      {projects.status === "done" && (
        <ul className="side-list">
          {projects.value.map((p) => (
            <Deletable
              key={p.id}
              name={p.name}
              question={t("projects.deleteAsk")}
              onDelete={() => onDeleteProject(p.id)}
            >
              <button
                type="button"
                className={p.id === project ? "side-item on" : "side-item"}
                aria-current={p.id === project || undefined}
                onClick={() => onProject(p.id)}
              >
                <Icon name="tex" size={14} />
                <span className="side-name">{p.name}</span>
              </button>
            </Deletable>
          ))}
        </ul>
      )}
    </>
  );
}

/** A row with a delete button (shown on hover and focus) that asks under the row first. */
function Deletable({
  name,
  question,
  onDelete,
  children,
}: {
  name: string;
  question: string;
  onDelete: () => Promise<void>;
  children: ReactNode;
}) {
  const { t } = useTranslation();
  const [asking, setAsking] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const close = () => {
    setAsking(false);
    setError(null);
  };
  const run = () => {
    setBusy(true);
    setError(null);
    onDelete().then(
      () => setBusy(false),
      (e: unknown) => {
        setBusy(false);
        setError(String(e));
      },
    );
  };
  return (
    <li>
      <div className="side-row">
        {children}
        <button
          type="button"
          className="ibtn side-delete"
          aria-label={t("sidebar.delete", { name })}
          title={t("files.deleteShort")}
          aria-expanded={asking}
          onClick={() => (asking ? close() : setAsking(true))}
        >
          <Icon name="x" size={13} />
        </button>
      </div>
      {asking && (
        <div
          className="notice confirm inline"
          role="group"
          aria-label={t("sidebar.delete", { name })}
          onKeyDown={(e) => {
            if (e.key !== "Escape") return;
            e.stopPropagation();
            close();
          }}
        >
          <p>{question}</p>
          {error && (
            <p className="error" role="alert">
              {error === "busy" ? t("sidebar.deleteBusy") : t("sidebar.deleteFailed", { message: error })}
            </p>
          )}
          <div className="confirm-actions">
            <button type="button" className="tbtn solid" disabled={busy} onClick={run}>
              {t("files.deleteShort")}
            </button>
            <button type="button" className="tbtn ghost" autoFocus onClick={close}>
              {t("files.cancel")}
            </button>
          </div>
        </div>
      )}
    </li>
  );
}

function LibraryTools({ onAdd, adding }: { onAdd: () => void; adding: boolean }) {
  const { t } = useTranslation();
  return (
    <div className="side-tools">
      <button
        type="button"
        className="tbtn"
        aria-pressed={adding}
        aria-label={t("add.title")}
        onClick={onAdd}
      >
        <Icon name="plus" size={14} />
        {t("add.title")}
      </button>
    </div>
  );
}
