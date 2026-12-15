import { useTranslation } from "react-i18next";
import type { PaperSummary } from "../api/generated";
import { Icon } from "../shell/icons";
import type { AsyncState } from "../useAsync";

interface Props {
  papers: AsyncState<PaperSummary[]>;
  selected: string | null;
  onSelect: (docId: string) => void;
  onAdd: () => void;
  /** Add paper is open: the plus button shows pressed. */
  adding: boolean;
}

/** The papers in the library, and the way to add one. Rendered inside a `SidePanel`; its
 *  plus button goes in the panel's head (`LibraryPanel.Tools`). */
export function LibraryPanel({ papers, selected, onSelect, onAdd, adding }: Props) {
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
                className={paper.doc_id === selected ? "side-item on" : "side-item"}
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
