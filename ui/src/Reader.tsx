import { useEffect, useRef, useState, type PointerEvent, type ReactNode } from "react";
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import type {
  Block,
  CheckIssue,
  LabelMode,
  LabelView,
  SectionSummary,
  SectionView,
  StoredTranslation,
} from "./api/generated";
import { BlockEditor } from "./edit/BlockEditor";
import type { EditTarget } from "./read/editing";
import { FigureLabels } from "./read/FigureLabels";
import { ReplaceBar } from "./read/ReplaceBar";
import type { TranslateProgress } from "./read/translate";
import { AssetContext, type AssetLoader, FigureView } from "./read/FigureView";
import { Formula, RichText } from "./richText";
import { Icon } from "./shell/icons";
import { SPLIT_MAX, SPLIT_MIN, clampSplit, type Layout } from "./shell/layout";
import { ResizeHandle } from "./shell/ResizeHandle";

export type Side = "left" | "right";

/** The sheet's divider column: room for the rule and the marks beside a translation. */
const SHEET_DIVIDER = 44;

/** The sheet's grid columns: left pane, divider, right pane. A hidden pane gets no width. With
 *  both shown, the right pane keeps `minRight` px, and the left one `minLeft` px before that. */
export function readerColumns(
  layout: Layout,
  split: number,
  divider = 28,
  minRight = 0,
  minLeft = 0,
): string {
  if (layout === "left") return `1fr ${divider}px 0`;
  if (layout === "right") return `0 ${divider}px 1fr`;
  let left = minRight > 0 ? `min(${split}%, calc(100% - ${minRight + divider}px))` : `${split}%`;
  if (minLeft > 0) left = `max(${minLeft}px, ${left})`;
  return `${left} ${divider}px 1fr`;
}

interface Props {
  view: SectionView;
  /** The section's entry in the table of contents, for its progress. */
  summary?: SectionSummary;
  /** Which side the translation is on. */
  translationSide: Side;
  /** Which panes show; a hidden pane is chosen by position, whatever it holds. */
  layout: Layout;
  /** The left pane's width, in % of the sheet, when both show. */
  split: number;
  onSplit: (pct: number) => void;
  onSwap: () => void;
  /** A translation of this section, running or just ended. */
  progress?: TranslateProgress;
  /** The unit whose translation is open in the editor. */
  editing?: EditTarget;
  /** A double-click on a translatable unit's translation. */
  onEdit?: (blockId: string) => void;
  onSave?: (text: string) => void;
  onCancelEdit?: () => void;
  /** Save again over the translation changed meanwhile (`editing.conflict`). */
  onConfirmReplace?: () => void;
  /** Choosing a block: a click on a translatable unit picks it instead of outlining it. */
  picking?: boolean;
  onPick?: (blockId: string) => void;
  /** A block to outline and scroll to, such as a search hit; a new `seq` does it again. */
  focus?: { blockId: string; seq: number };
  /** A question asked inline under one unit's translation. */
  question?: { blockId: string; message: string; onReplace: () => void; onCancel: () => void };
  /** Gets a figure's file; without it figures show as boxes. */
  loadAsset?: AssetLoader;
  /** The paper's choice for the words in its figures, to say where each label goes. */
  labelMode?: LabelMode;
  /** Keep a figure label's original words, or translate it again. */
  onKeepLabel?: (labelId: string, kept: boolean) => void;
  labelError?: { labelId: string; message: string } | null;
}

/** A failed save, in the user's language; `set_aside_not_found` comes as a code. */
function editError(error: string, t: TFunction): string {
  return error === "set_aside_not_found"
    ? t("edit.setAsideGone")
    : t("edit.failed", { message: error });
}

/** One original block and its translation share a row, so the two panes stay level. A
 *  divider runs between them: drag it to resize, ⇄ on it to swap the sides. */
export function Reader({
  view,
  summary,
  translationSide,
  layout,
  split,
  onSplit,
  onSwap,
  progress,
  editing,
  onEdit,
  onSave,
  onCancelEdit,
  onConfirmReplace,
  picking = false,
  onPick,
  question,
  focus,
  loadAsset,
  labelMode = "place",
  onKeepLabel,
  labelError,
}: Props) {
  const { t } = useTranslation();
  const [selected, setSelected] = useState<string | null>(null);
  // A new focus outlines its block (state adjusted while rendering, as React advises).
  const [focusSeq, setFocusSeq] = useState<number | null>(null);
  if (focus && focus.seq !== focusSeq) {
    setFocusSeq(focus.seq);
    setSelected(focus.blockId);
  }
  // ...and scrolls to it once its row is on screen (the section may still be loading).
  const scrolledSeq = useRef<number | null>(null);
  useEffect(() => {
    if (!focus || scrolledSeq.current === focus.seq) return;
    const row = document.querySelector(`[data-block="${CSS.escape(focus.blockId)}"]`);
    if (!row) return;
    scrolledSeq.current = focus.seq;
    row.scrollIntoView?.({ block: "center" });
  });
  const labelsRef = useRef<HTMLDivElement>(null);
  const dragging = useRef(false);

  /** Pointer x → the left pane's share of a row's content box, in %. */
  const toPct = (clientX: number) => {
    const row = labelsRef.current;
    if (!row) return split;
    const rect = row.getBoundingClientRect();
    const pad = parseFloat(getComputedStyle(row).paddingLeft) || 0;
    const width = rect.width - 2 * pad;
    if (width <= 0) return split;
    return clampSplit(((clientX - rect.left - pad) / width) * 100);
  };

  // Every divider cell below the labels drags too; only the labels' one is a separator
  // for the keyboard and screen readers.
  const midDrag = {
    onPointerDown: (e: PointerEvent<HTMLDivElement>) => {
      if (layout !== "both") return;
      e.preventDefault();
      dragging.current = true;
      e.currentTarget.setPointerCapture?.(e.pointerId);
    },
    onPointerMove: (e: PointerEvent<HTMLDivElement>) => {
      if (dragging.current) onSplit(toPct(e.clientX));
    },
    onPointerUp: () => {
      dragging.current = false;
    },
    onPointerCancel: () => {
      dragging.current = false;
    },
    onClick: (e: React.MouseEvent) => e.stopPropagation(),
  };

  const shows = (position: Side) => layout === "both" || layout === position;
  /** Original and translation, ordered by position: [left, right]. */
  const byPosition = <T,>(original: T, translation: T): [T, T] =>
    translationSide === "left" ? [translation, original] : [original, translation];

  const cell = (
    position: Side,
    kind: "original" | "translation",
    content: ReactNode,
    id: string,
    translatable: boolean,
  ) => {
    if (!shows(position)) {
      return <div key={position} className={`cell ${kind} hidden`} aria-hidden />;
    }
    if (kind === "original") {
      return (
        <div key={position} className="cell original">
          {content}
        </div>
      );
    }
    const open = editing?.blockId === id;
    return (
      <div
        key={position}
        className={open ? "cell translation editing" : "cell translation"}
        onDoubleClick={translatable && !open ? () => onEdit?.(id) : undefined}
      >
        {open ? editor(editing) : content}
        {!open && asked(id)}
      </div>
    );
  };

  /** The question asked under unit `id`, if there is one. */
  const asked = (id: string) =>
    question?.blockId === id && (
      <ReplaceBar
        message={question.message}
        onReplace={question.onReplace}
        onCancel={question.onCancel}
      />
    );

  const editor = (target: EditTarget) => (
    <>
      <BlockEditor
        key={`${target.blockId}:${target.initial}`}
        initial={target.initial}
        source={target.source}
        view={view}
        saving={target.saving}
        issues={target.issues}
        onSave={(text) => onSave?.(text)}
        onCancel={() => onCancelEdit?.()}
      />
      {target.error !== null && (
        <p className="notice inline" role="alert">
          {editError(target.error, t)}
        </p>
      )}
      {target.conflict !== null && (
        <ReplaceBar
          message={t("edit.changedMeanwhile")}
          onReplace={() => onConfirmReplace?.()}
          onCancel={() => onCancelEdit?.()}
        />
      )}
    </>
  );

  /** A unit the running translation has not reached yet. */
  const waiting = (id: string, translatable: boolean) =>
    translatable && progress?.running === true && !progress.finished.includes(id);

  const figureLabels = (block: Block, labels: LabelView[]) =>
    (block.type === "figure" || block.type === "table") && (
      <FigureLabels
        block={block}
        labels={labels}
        view={view}
        mode={labelMode}
        selected={selected}
        waiting={(id) => waiting(id, true)}
        open={(id) => ({
          editor: editing?.blockId === id ? editor(editing) : undefined,
          question: asked(id),
        })}
        onEdit={(id) => onEdit?.(id)}
        onKeep={onKeepLabel}
        onPick={picking ? onPick : undefined}
        error={labelError}
        checks={(issues) => <Checks issues={issues} />}
      />
    );

  const row = (id: string, original: ReactNode, translation: ReactNode, translatable: boolean) => {
    const [left, right] = byPosition<["original" | "translation", ReactNode]>(
      ["original", original],
      ["translation", translation],
    );
    return (
      <div
        key={id}
        className={["row", id === selected && "on", waiting(id, translatable) && "waiting"]
          .filter(Boolean)
          .join(" ")}
        data-block={id}
        onClick={() =>
          picking
            ? translatable && onPick?.(id)
            : setSelected(id === selected ? null : id)
        }
      >
        {cell("left", left[0], left[1], id, translatable)}
        <div className="mid" aria-hidden {...midDrag} />
        {cell("right", right[0], right[1], id, translatable)}
      </div>
    );
  };

  const [leftLabel, rightLabel] = byPosition<ReactNode>(
    t("reader.original"),
    <>
      {t("reader.translation")}
      {progress?.running ? (
        <span className="count">
          {t("translate.running", { done: progress.done, total: progress.total })}
        </span>
      ) : (
        summary && (
          <span className="count">
            {t("reader.count", {
              done: summary.translated_blocks,
              total: summary.translatable_blocks,
            })}
          </span>
        )
      )}
      {progress?.running && (
        <span
          className="progress"
          role="progressbar"
          aria-label={t("translate.running", { done: progress.done, total: progress.total })}
          aria-valuemin={0}
          aria-valuemax={progress.total}
          aria-valuenow={progress.done}
        >
          <span style={{ width: `${progress.total ? (progress.done / progress.total) * 100 : 0}%` }} />
        </span>
      )}
      {progress?.stopped && (
        <span className="failed-note">
          {t("translate.stoppedAt", { done: progress.done, total: progress.total })}
        </span>
      )}
      {progress && !progress.running && progress.failed > 0 && (
        <span className="failed-note">{t("translate.failed", { count: progress.failed })}</span>
      )}
    </>,
  );
  const label = (position: Side, content: ReactNode) =>
    shows(position) ? <span>{content}</span> : <span aria-hidden />;

  return (
    <AssetContext.Provider value={loadAsset ?? null}>
      <div
        className={["sheet", picking && "picking", layout !== "both" && "single"].filter(Boolean).join(" ")}
        style={{ "--cols": readerColumns(layout, split, SHEET_DIVIDER) } as React.CSSProperties}>
        <div className="row labels" ref={labelsRef}>
          {label("left", leftLabel)}
          <ResizeHandle
            className="mid"
            label={t("shell.resizePanes")}
            value={split}
            min={SPLIT_MIN}
            max={SPLIT_MAX}
            step={5}
            toValue={toPct}
            onChange={(pct) => onSplit(clampSplit(pct))}
          >
            <button
              type="button"
              className="swap"
              aria-label={t("shell.swap")}
              title={t("shell.swap")}
              onClick={onSwap}
            >
              <Icon name="swap" size={14} />
            </button>
          </ResizeHandle>
          {label("right", rightLabel)}
        </div>
        {view.heading.trim() !== "" &&
          row(
            `${view.section_id}.h`,
            <h2>
              <RichText text={view.heading} view={view} />
            </h2>,
            <Translated
              translation={view.heading_translation ?? null}
              view={view}
              checks={view.heading_checks}
            >
              {(text) => <h2>{text}</h2>}
            </Translated>,
            true,
          )}
        {view.blocks.map(({ block, translation, checks, labels }) =>
          row(
            block.id,
            <Original block={block} view={view} />,
            <TranslatedBlock
              block={block}
              translation={translation ?? null}
              view={view}
              checks={checks}
              labels={figureLabels(block, labels ?? [])}
            />,
            translatable(block),
          ),
        )}
      </div>
    </AssetContext.Provider>
  );
}

/** Whether the pipeline translates this block (`Block::translatable_text` in Rust). */
function translatable(block: Block): boolean {
  switch (block.type) {
    case "paragraph":
      return true;
    case "figure":
    case "table":
      return block.caption != null;
    case "equation":
    case "code":
      return false;
  }
}

function Original({ block, view }: { block: Block; view: SectionView }) {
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
      return <pre className="code code-block">{block.text}</pre>;
    case "figure":
      return (
        <figure>
          <FigureView asset={block.asset} />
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
  checks,
  labels,
}: {
  block: Block;
  translation: StoredTranslation | null;
  view: SectionView;
  checks: CheckIssue[];
  /** The list of a figure's or a table's labels. */
  labels: ReactNode;
}) {
  switch (block.type) {
    case "equation":
    case "code":
      return <Original block={block} view={view} />;
    case "paragraph":
      return (
        <Translated translation={translation} view={view} checks={checks}>
          {(text) => <p>{text}</p>}
        </Translated>
      );
    case "figure":
      return (
        <figure>
          <FigureView asset={block.asset} />
          {block.caption && (
            <Translated translation={translation} view={view} checks={checks}>
              {(text) => <figcaption>{text}</figcaption>}
            </Translated>
          )}
          {labels}
        </figure>
      );
    case "table":
      return (
        <figure>
          {block.caption && (
            <Translated translation={translation} view={view} checks={checks}>
              {(text) => <figcaption>{text}</figcaption>}
            </Translated>
          )}
          <pre className="code">{block.markdown}</pre>
          {labels}
        </figure>
      );
  }
}

/** A translation with its status marks, or a note that there is none yet. */
function Translated({
  translation,
  view,
  checks = [],
  children,
}: {
  translation: StoredTranslation | null;
  view: SectionView;
  checks?: CheckIssue[];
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
      <Checks issues={checks} />
    </div>
  );
}

/** What the automatic checks found in one translation. */
function Checks({ issues }: { issues: CheckIssue[] }) {
  const { t } = useTranslation();
  if (issues.length === 0) return null;
  return (
    <ul className="checks" aria-label={t("reader.checks.title")}>
      {issues.map((issue, i) => (
        <li key={i}>{checkText(issue, t)}</li>
      ))}
    </ul>
  );
}

/** One line for a deterministic check that a translation did not pass. */
export function checkText(issue: CheckIssue, t: TFunction): string {
  switch (issue.kind) {
    case "numbers": {
      const parts: string[] = [];
      if (issue.missing.length > 0)
        parts.push(t("reader.checks.missing", { list: issue.missing.join(", ") }));
      if (issue.added.length > 0)
        parts.push(t("reader.checks.added", { list: issue.added.join(", ") }));
      return t("reader.checks.numbers", { detail: parts.join("; ") });
    }
    case "term_not_used":
      return issue.target_term
        ? t("reader.checks.termNotUsed", { source: issue.source_term, target: issue.target_term })
        : t("reader.checks.termKept", { source: issue.source_term });
    case "length":
      return t("reader.checks.length", { percent: issue.percent });
    case "colloquial":
      return t("reader.checks.colloquial", { word: issue.word });
    case "foreign_digits":
      return t("reader.checks.foreignDigits");
    case "untranslated":
      return t("reader.checks.untranslated");
    case "space_before_punctuation":
      return t("reader.checks.spaceBeforePunctuation");
    case "space_in_parentheses":
      return t("reader.checks.spaceInParentheses");
    case "heading_period":
      return t("reader.checks.headingPeriod");
  }
}
