import { useTranslation } from "react-i18next";
import type { PaperSummary } from "./api/generated";
import type { AsyncState } from "./useAsync";

interface Props {
  papers: AsyncState<PaperSummary[]>;
  selected: string | null;
  onSelect: (docId: string) => void;
}

export function Sidebar({ papers, selected, onSelect }: Props) {
  const { t } = useTranslation();
  return (
    <nav className="sidebar">
      <div className="sidebar-label">{t("sidebar.library")}</div>
      {papers.status === "failed" && (
        <p className="muted">{t("sidebar.loadFailed", { message: papers.message })}</p>
      )}
      {papers.status === "done" && papers.value.length === 0 && (
        <p className="muted">{t("sidebar.empty")}</p>
      )}
      {papers.status === "done" && (
        <ul className="sidebar-list">
          {papers.value.map((paper) => (
            <li key={paper.doc_id}>
              <button
                type="button"
                className={paper.doc_id === selected ? "sidebar-item on" : "sidebar-item"}
                title={t("sidebar.progress", {
                  done: paper.translated_blocks,
                  total: paper.translatable_blocks,
                })}
                onClick={() => onSelect(paper.doc_id)}
              >
                {paper.title}
              </button>
            </li>
          ))}
        </ul>
      )}
    </nav>
  );
}
