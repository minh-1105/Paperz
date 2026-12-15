import { useTranslation } from "react-i18next";
import type { PaperOverview } from "../api/generated";
import type { AsyncState } from "../useAsync";

interface Props {
  /** The open paper's table of contents; absent when no paper is open. */
  overview?: AsyncState<PaperOverview>;
  section: string | null;
  onSection: (sectionId: string) => void;
}

/** The open paper's sections, with its progress at the top. */
export function ContentsPanel({ overview, section, onSection }: Props) {
  const { t } = useTranslation();
  if (!overview) return <p className="muted">{t("main.pickPaper")}</p>;
  if (overview.status === "failed") return <p className="muted">{overview.message}</p>;
  if (overview.status !== "done") return null;
  const sections = overview.value.sections;
  const done = sections.reduce((n, s) => n + s.translated_blocks, 0);
  const total = sections.reduce((n, s) => n + s.translatable_blocks, 0);
  return (
    <>
      <div className="side-progress muted" title={t("sidebar.progress", { done, total })}>
        {t("contents.progress", { done, total })}
      </div>
      <ul className="side-list">
        {sections.map((s) => (
          <li key={s.id}>
            <button
              type="button"
              className={s.id === section ? "side-item on" : "side-item"}
              style={{ paddingLeft: 6 + (Math.max(s.level, 1) - 1) * 12 }}
              onClick={() => onSection(s.id)}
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
  );
}
