import { useState, type CSSProperties } from "react";
import { useTranslation } from "react-i18next";
import { Icon } from "../shell/icons";
import { childrenEnd, currentHeading, type OutlineItem } from "./outline";

interface Props {
  items: OutlineItem[];
  /** The editor's line (or its heading's), 1-based; `null` above the first heading. */
  cursorLine: number | null;
  /** `index` is the heading's place in `items`. */
  onGoto: (line: number, index: number) => void;
}

/** The headings of the open file, indented by level; one with headings under it folds. */
export function OutlinePane({ items, cursorLine, onGoto }: Props) {
  const { t } = useTranslation();
  const [folded, setFolded] = useState<ReadonlySet<string>>(new Set());
  const current = cursorLine === null ? null : currentHeading(items, cursorLine);

  const toggle = (key: string) =>
    setFolded((set) => {
      const next = new Set(set);
      if (!next.delete(key)) next.add(key);
      return next;
    });

  const rows = [];
  // How many headings of each level and title came before: with them a heading is known
  // again after edits above it have moved its line.
  const seen = new Map<string, number>();
  const keys = items.map((item) => {
    const name = JSON.stringify([item.level, item.title]);
    const nth = seen.get(name) ?? 0;
    seen.set(name, nth + 1);
    return `${name}${nth}`;
  });
  for (let index = 0; index < items.length; ) {
    const item = items[index] as OutlineItem;
    const key = keys[index] as string;
    const end = childrenEnd(items, index);
    const parent = end > index + 1;
    const closed = parent && folded.has(key);
    const title = item.title || "…";
    const at = index;
    // A current heading folded away is shown by the folded one above it.
    const marked = current !== null && (current === at || (closed && current > at && current < end));
    rows.push(
      <li key={index}>
        <div className="tree-row" style={{ "--level": item.level } as CSSProperties}>
          {parent ? (
            <button
              type="button"
              className="outline-fold"
              aria-label={t(closed ? "files.outlineUnfold" : "files.outlineFold", { name: title })}
              aria-expanded={!closed}
              onClick={() => toggle(key)}
            >
              <span className={closed ? "chev" : "chev open"} aria-hidden>
                <Icon name="chevron" size={12} />
              </span>
            </button>
          ) : (
            <span className="outline-fold" aria-hidden />
          )}
          <button
            type="button"
            className="tree-item"
            aria-current={marked ? "location" : undefined}
            onClick={() => onGoto(item.line, at)}
          >
            <span className="t">{title}</span>
          </button>
        </div>
      </li>,
    );
    index = closed ? end : index + 1;
  }

  return <ul className="tree outline">{rows}</ul>;
}
