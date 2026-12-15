import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { Block, SectionSummary, SectionView, StoredTranslation } from "./api/generated";
import { Formula, RichText } from "./richText";

export type Side = "left" | "right";

interface Props {
  view: SectionView;
  /** The section's entry in the table of contents, for its progress. */
  summary?: SectionSummary;
  /** Which side the translation is on. */
  translationSide: Side;
}

/** One original block and its translation share a row, so the two columns stay level. */
export function Reader({ view, summary, translationSide }: Props) {
  const { t } = useTranslation();
  const [selected, setSelected] = useState<string | null>(null);

  const row = (id: string, original: React.ReactNode, translation: React.ReactNode) => {
    const cells = [
      <div key="o" className="cell original">
        {original}
      </div>,
      <div key="t" className="cell translation">
        {translation}
      </div>,
    ];
    if (translationSide === "left") cells.reverse();
    return (
      <div
        key={id}
        className={id === selected ? "row on" : "row"}
        data-block={id}
        onClick={() => setSelected(id === selected ? null : id)}
      >
        {cells}
      </div>
    );
  };

  const labels = [
    <span key="o">{t("reader.original")}</span>,
    <span key="t">
      {t("reader.translation")}
      {summary && (
        <span className="count">
          {t("reader.count", {
            done: summary.translated_blocks,
            total: summary.translatable_blocks,
          })}
        </span>
      )}
    </span>,
  ];
  if (translationSide === "left") labels.reverse();

  return (
    <div className="sheet">
      <div className="row labels">{labels}</div>
      {view.heading.trim() !== "" &&
        row(
        `${view.section_id}.h`,
        <h2>
          <RichText text={view.heading} view={view} />
        </h2>,
        <Translated translation={view.heading_translation ?? null} view={view}>
          {(text) => <h2>{text}</h2>}
        </Translated>,
      )}
      {view.blocks.map(({ block, translation }) =>
        row(
          block.id,
          <Original block={block} view={view} />,
          <TranslatedBlock block={block} translation={translation ?? null} view={view} />,
        ),
      )}
    </div>
  );
}

function Original({ block, view }: { block: Block; view: SectionView }) {
  const { t } = useTranslation();
  switch (block.type) {
    case "paragraph":
      return (
        <p>
          <RichText text={block.text} view={view} />
        </p>
      );
    case "equation":
      return <Formula latex={block.latex} display />;
    case "code":
      return <pre className="code">{block.text}</pre>;
    case "figure":
      return (
        <figure>
          <div className="figure-box">{t("reader.figure")}</div>
          {block.caption && (
            <figcaption>
              <RichText text={block.caption} view={view} />
            </figcaption>
          )}
        </figure>
      );
    case "table":
      return (
        <figure>
          {block.caption && (
            <figcaption>
              <RichText text={block.caption} view={view} />
            </figcaption>
          )}
          <pre className="code">{block.markdown}</pre>
        </figure>
      );
  }
}

/** The translation side of a block. Equations and code are never translated, so they repeat. */
function TranslatedBlock({
  block,
  translation,
  view,
}: {
  block: Block;
  translation: StoredTranslation | null;
  view: SectionView;
}) {
  const { t } = useTranslation();
  switch (block.type) {
    case "equation":
    case "code":
      return <Original block={block} view={view} />;
    case "paragraph":
      return (
        <Translated translation={translation} view={view}>
          {(text) => <p>{text}</p>}
        </Translated>
      );
    case "figure":
      return (
        <figure>
          <div className="figure-box">{t("reader.figure")}</div>
          {block.caption && (
            <Translated translation={translation} view={view}>
              {(text) => <figcaption>{text}</figcaption>}
            </Translated>
          )}
        </figure>
      );
    case "table":
      return (
        <figure>
          {block.caption && (
            <Translated translation={translation} view={view}>
              {(text) => <figcaption>{text}</figcaption>}
            </Translated>
          )}
          <pre className="code">{block.markdown}</pre>
        </figure>
      );
  }
}

/** A translation with its status marks, or a note that there is none yet. */
function Translated({
  translation,
  view,
  children,
}: {
  translation: StoredTranslation | null;
  view: SectionView;
  children: (text: React.ReactNode) => React.ReactNode;
}) {
  const { t } = useTranslation();
  if (!translation) return <p className="untranslated">{t("reader.untranslated")}</p>;
  const review = translation.status === "needs_review";
  const human = translation.origin === "human";
  return (
    <div className={review ? "translated needs-review" : "translated"}>
      {review && (
        <span className="mark" title={t("reader.needsReview")}>
          !
        </span>
      )}
      {human && <span className="mark dot" title={t("reader.human")} />}
      {children(<RichText text={translation.text} view={view} />)}
    </div>
  );
}
