import { useTranslation } from "react-i18next";
import type { PaperOverview, PaperSummary } from "./api/generated";
import type { AsyncState } from "./useAsync";

interface Props {
  papers: AsyncState<PaperSummary[]>;
  selected: string | null;
  onSelect: (docId: string) => void;
  /** The open paper's table of contents, once a paper is selected. */
  overview?: AsyncState<PaperOverview>;
  section?: string | null;
  onSection?: (sectionId: string) => void;
  onAdd?: () => void;
  adding?: boolean;
}

export function Sidebar({
  papers,
  selected,
  onSelect,
  overview,
  section,
  onSection,
  onAdd,
  adding = false,
}: Props) {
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
      <button type="button" className={adding ? "sidebar-item on" : "sidebar-item"} onClick={onAdd}>
        {t("sidebar.add")}
      </button>
      {overview?.status === "done" && (
        <>
          <div className="sidebar-label spaced">{t("sidebar.contents")}</div>
          <ul className="sidebar-list">
            {overview.value.sections.map((s) => (
              <li key={s.id}>
                <button
                  type="button"
                  className={s.id === section ? "sidebar-item on" : "sidebar-item"}
                  style={{ paddingLeft: 6 + (Math.max(s.level, 1) - 1) * 12 }}
                  onClick={() => onSection?.(s.id)}
                >
                  {s.heading.trim() === "" ? t("sidebar.untitled") : s.heading}
                  {s.translatable_blocks > 0 && s.translated_blocks === s.translatable_blocks && (
                    <span className="done-mark"> ✓</span>
                  )}
                </button>
              </li>
            ))}
          </ul>
        </>
      )}
      {overview?.status === "failed" && <p className="muted">{overview.message}</p>}
    </nav>
  );
}
