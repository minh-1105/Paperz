// The words drawn inside a figure or in a table's cells, listed under its translated caption: the original, the
// translation, and where it goes in a translated PDF. Double-click edits one, like a block.
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import type { Block, CheckIssue, LabelMode, LabelView, SectionView } from "../api/generated";
import { RichText } from "../richText";
import { keptByYou, placementIn } from "./labelMode";

export interface FigureLabelsProps {
  block: Extract<Block, { type: "figure" | "table" }>;
  labels: LabelView[];
  view: SectionView;
  /** The paper's choice for its translated PDF. */
  mode: LabelMode;
  /** The label outlined, such as a search hit. */
  selected: string | null;
  waiting: (id: string) => boolean;
  /** The editor or a question that belongs to a label, if it is open there. */
  open: (id: string) => { editor?: ReactNode; question?: ReactNode };
  onEdit: (id: string) => void;
  /** Keep the original words, or translate them again. */
  onKeep?: (id: string, kept: boolean) => void;
  /** Set while a set-aside translation waits for a unit: a click picks the label. */
  onPick?: (id: string) => void;
  /** Why the last keep/translate switch of a label failed. */
  error?: { labelId: string; message: string } | null;
  checks: (issues: CheckIssue[]) => ReactNode;
}

export function FigureLabels({
  block,
  labels,
  view,
  mode,
  selected,
  waiting,
  open,
  onEdit,
  onKeep,
  onPick,
  error,
  checks,
}: FigureLabelsProps) {
  const { t } = useTranslation();
  const sources = block.labels ?? [];
  if (sources.length === 0) return null;
  const title = t(block.type === "table" ? "reader.labels.tableTitle" : "reader.labels.title");
  return (
    <section className="flabels" aria-label={title}>
      <h4>{title}</h4>
      <ul>
        {sources.map((label) => {
          const shown = labels.find((l) => l.id === label.id) ?? { id: label.id, checks: [] };
          const { editor, question } = open(label.id);
          const kept = keptByYou(label, shown);
          const place = placementIn(mode, view, block.id, shown);
          // What the place is called: a table's cells are not "in the figure".
          const where =
            block.type !== "table" ? place : place === "kept" ? "tableKept" : place && "table";
          const review = shown.translation?.status === "needs_review";
          return (
            <li
              key={label.id}
              data-block={label.id}
              className={[
                label.id === selected && "on",
                waiting(label.id) && "waiting",
                review && "needs-review",
              ]
                .filter(Boolean)
                .join(" ")}
              onClick={
                onPick &&
                ((e) => {
                  e.stopPropagation();
                  onPick(label.id);
                })
              }
              onDoubleClick={(e) => {
                // The caption's cell must not open its own editor.
                e.stopPropagation();
                if (!editor) onEdit(label.id);
              }}
            >
              <span className="flabel-source">
                <RichText text={label.text} view={view} />
              </span>
              {editor ?? (
                <>
                  <span className="flabel-text">
                    {review && (
                      <span className="flabel-mark" title={t("reader.needsReview")}>
                        !
                      </span>
                    )}
                    {!shown.translation ? (
                      <span className="untranslated">{t("reader.untranslated")}</span>
                    ) : (
                      !kept && <RichText text={shown.translation.text} view={view} />
                    )}
                  </span>
                  {place && (
                    <span className={`flabel-place ${place}`} title={t(`reader.labels.${where}Hint`)}>
                      {t(`reader.labels.${where}`)}
                    </span>
                  )}
                  {onKeep && !onPick && (
                    <button
                      type="button"
                      className="mini"
                      title={t(kept ? "reader.labels.doTranslateHint" : "reader.labels.doKeepHint")}
                      onClick={(e) => {
                        e.stopPropagation();
                        onKeep(label.id, !kept);
                      }}
                      onDoubleClick={(e) => e.stopPropagation()}
                    >
                      {t(kept ? "reader.labels.doTranslate" : "reader.labels.doKeep")}
                    </button>
                  )}
                  {checks(shown.checks)}
                </>
              )}
              {question}
              {error?.labelId === label.id && (
                <p className="notice inline" role="alert">
                  {t("edit.failed", { message: error.message })}
                </p>
              )}
            </li>
          );
        })}
      </ul>
    </section>
  );
}
