import { useEffect, useId, useMemo, useRef, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import type { FileEntry } from "../api/generated";
import { Icon, type IconName } from "./icons";
import { PairMark } from "./PairMark";
import { buildItems, rankItems, type QuickItem, type QuickSources } from "./quickList";
import type { RecentEntry } from "./recent";

interface Props {
  sources: Omit<QuickSources, "otherTrees">;
  /** What is open now, left out of the list before anything is typed. */
  current: RecentEntry | null;
  /** A project's tree, to check its recent files. */
  loadTree: (projectId: string) => Promise<FileEntry[]>;
  onOpen: (item: QuickItem) => void;
  onClose: () => void;
}

const ICONS: Record<QuickItem["kind"], IconName> = {
  paper: "library",
  project: "tex",
  file: "files",
  section: "contents",
};

/** `name` with the letters at `marks` in `<mark>`, as the Search panel marks hits. */
function marked(name: string, marks: number[]): ReactNode[] {
  const on = new Set(marks);
  const out: ReactNode[] = [];
  let start = 0;
  for (let i = 1; i <= name.length; i++) {
    if (i === name.length || on.has(i) !== on.has(start)) {
      const piece = name.slice(start, i);
      out.push(on.has(start) ? <mark key={start}>{piece}</mark> : piece);
      start = i;
    }
  }
  return out;
}

/** Ctrl+P: a search box over the panes that opens a paper, project, file or section. */
export function QuickOpen({ sources, current, loadTree, onOpen, onClose }: Props) {
  const { t } = useTranslation();
  const box = useRef<HTMLDivElement>(null);
  const listId = useId();
  const [query, setQuery] = useState("");
  const [selected, setSelected] = useState(0);
  const [otherTrees, setOtherTrees] = useState<Record<string, FileEntry[]>>({});
  // Esc closes this box only: caught on the window before the document's listeners (menus,
  // the App's own Escape) can hear it. A press outside closes it too.
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.stopPropagation();
      onClose();
    };
    const press = (e: PointerEvent) => {
      if (box.current && !box.current.contains(e.target as Node)) onClose();
    };
    window.addEventListener("keydown", key, true);
    document.addEventListener("pointerdown", press);
    return () => {
      window.removeEventListener("keydown", key, true);
      document.removeEventListener("pointerdown", press);
    };
  }, [onClose]);

  // Focus goes back where it was when quick open closes. Taken at the first render: by the
  // time effects run, the box's input has it.
  const [before] = useState(() => document.activeElement);
  useEffect(
    () => () => {
      if (before instanceof HTMLElement && before.isConnected) before.focus();
    },
    [before],
  );

  // Other projects' trees, once, to know which of their recent files still exist.
  const { recent, openProject } = sources;
  useEffect(() => {
    let live = true;
    const others = new Set(
      recent.flatMap((e) =>
        e.kind === "file" && e.projectId !== openProject?.id ? [e.projectId] : [],
      ),
    );
    for (const id of others) {
      loadTree(id).then(
        (tree) => {
          if (!live) return;
          setOtherTrees((trees) => ({ ...trees, [id]: tree }));
          // The list changed under the pick: start from its first row again.
          setSelected(0);
        },
        () => {
          // A project that cannot be read only leaves its files out.
        },
      );
    }
    return () => {
      live = false;
    };
    // Asked once per opening: the lists do not change while it is open.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const rows = useMemo(
    () => rankItems(buildItems({ ...sources, otherTrees }), query, sources.recent, current),
    [sources, otherTrees, query, current],
  );
  const shown = rows.length === 0 ? -1 : Math.min(selected, rows.length - 1);
  const optionId = (i: number) => `${listId}-${i}`;
  useEffect(() => {
    if (shown < 0) return;
    document.getElementById(`${listId}-${shown}`)?.scrollIntoView?.({ block: "nearest" });
  }, [shown, listId]);

  const open = (item: QuickItem) => {
    onOpen(item);
    onClose();
  };

  const key = (e: React.KeyboardEvent) => {
    // The Enter that ends a word in a composing keyboard (Telex) is not a pick.
    if (rows.length === 0 || e.nativeEvent.isComposing) return;
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const step = e.key === "ArrowDown" ? 1 : -1;
      setSelected((shown + step + rows.length) % rows.length);
    } else if (e.key === "Enter") {
      e.preventDefault();
      const row = rows[shown];
      if (row) open(row.item);
    }
  };

  return (
    <div className="quick-open" ref={box} role="dialog" aria-label={t("quickOpen.label")}>
      <input
        className="quick-input"
        role="combobox"
        aria-expanded
        aria-controls={listId}
        aria-activedescendant={shown >= 0 ? optionId(shown) : undefined}
        aria-label={t("quickOpen.label")}
        placeholder={t("quickOpen.placeholder")}
        autoFocus
        spellCheck={false}
        value={query}
        onChange={(e) => {
          setQuery(e.target.value);
          setSelected(0);
        }}
        onKeyDown={key}
      />
      <ul className="quick-list" id={listId} role="listbox" aria-label={t("quickOpen.label")}>
        {rows.map(({ item, marks }, i) => (
          <li
            key={`${item.kind}:${item.kind === "file" ? item.projectId : ""}:${item.id}`}
            id={optionId(i)}
            role="option"
            aria-selected={i === shown}
            className={i === shown ? "quick-row on" : "quick-row"}
            onPointerMove={() => i !== shown && setSelected(i)}
            onClick={() => open(item)}
          >
            <Icon name={ICONS[item.kind]} />
            <span className="sr">{t(`quickOpen.kind.${item.kind}`)}</span>
            <span className="quick-name">{marked(item.name, marks)}</span>
            {item.kind === "project" && item.pair && <PairMark />}
            {item.detail !== "" && <span className="quick-detail">{item.detail}</span>}
          </li>
        ))}
      </ul>
      {rows.length === 0 && <p className="quick-none muted">{t("quickOpen.none")}</p>}
    </div>
  );
}
