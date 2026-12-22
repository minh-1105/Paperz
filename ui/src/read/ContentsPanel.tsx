import { useTranslation } from "react-i18next";
import type { PaperOverview } from "../api/generated";
import { Meter, ProgressMark } from "../shell/ProgressMark";
import type { AsyncState } from "../useAsync";

interface Props {
  /** The open paper's table of contents; absent when no paper is open. */
  overview?: AsyncState<PaperOverview>;
  section: string | null;
  /** The section being translated, if any. */
  running?: string | null;
  onSection: (sectionId: string) => void;
}

/** The open paper's sections, with its progress at the top. */
export function ContentsPanel({ overview, section, running, onSection }: Props) {
  const { t } = useTranslation();
  if (!overview) return <p className="muted">{t("main.pickPaper")}</p>;
  if (overview.status === "failed") return <p className="muted">{overview.message}</p>;
  if (overview.status !== "done") return null;
  const sections = overview.value.sections;
  const done = sections.reduce((n, s) => n + s.translated_blocks, 0);
  const total = sections.reduce((n, s) => n + s.translatable_blocks, 0);
  return (
    <>
      <div className="side-progress">
        <span>{t("sidebar.progress", { done, total })}</span>
        <Meter done={done} total={total} />
      </div>
      <ul className="side-list">
        {sections.map((s) => (
          <li key={s.id}>
            <button
              type="button"
              className={s.id === section ? "side-item on" : "side-item"}
              aria-current={s.id === section || undefined}
              aria-busy={s.id === running || undefined}
              title={t("sidebar.progress", {
                done: s.translated_blocks,
                total: s.translatable_blocks,
              })}
              style={{ paddingLeft: 8 + (Math.max(s.level, 1) - 1) * 12 }}
              onClick={() => onSection(s.id)}
            >
              {s.id === running && (
                <span className="run-mark">
                  <span aria-hidden>▸</span>
                  <span className="sr">{t("contents.running")}</span>
                </span>
              )}
              <span className="side-name">
                {s.heading.trim() === "" ? t("sidebar.untitled") : s.heading}
              </span>
              {s.needs_review > 0 && (
                <span className="review-mark" title={t("contents.review", { count: s.needs_review })}>
                  <span aria-hidden>!</span>
                  <span className="sr">{t("contents.review", { count: s.needs_review })}</span>
                </span>
              )}
              <ProgressMark done={s.translated_blocks} total={s.translatable_blocks} />
            </button>
          </li>
        ))}
      </ul>
    </>
  );
}
