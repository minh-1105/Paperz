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
            <li key={paper.doc_id}>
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
            </li>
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
            <li key={p.id}>
              <button
                type="button"
                className={p.id === project ? "side-item on" : "side-item"}
                aria-current={p.id === project || undefined}
                onClick={() => onProject(p.id)}
              >
                <Icon name="tex" size={14} />
                <span className="side-name">{p.name}</span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </>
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
