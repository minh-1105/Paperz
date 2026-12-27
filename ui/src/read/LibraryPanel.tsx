import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import type { PaperSummary, ProjectMeta } from "../api/generated";
import { Tooltip } from "../components/ui/tooltip-clean";
import { Icon } from "../shell/icons";
import { PairMark } from "../shell/PairMark";
import { ProgressMark } from "../shell/ProgressMark";
import { useDismiss } from "../shell/useDismiss";
import type { AsyncState } from "../useAsync";
import { texErrorText } from "../write/NewProject";
import { XliffActions, type XliffApi } from "./XliffActions";

interface Props {
  papers: AsyncState<PaperSummary[]>;
  selected: string | null;
  onSelect: (docId: string) => void;
  onAdd: () => void;
  /** Add paper is open: the plus button shows pressed. */
  adding: boolean;
  projects: AsyncState<ProjectMeta[]>;
  /** The project open in write mode. */
  project: string | null;
  onProject: (id: string) => void;
  onNewProject: () => void;
  /** Asks for a `.tex` on the machine and opens it where it is; rejects with an error code. */
  onOpenTex?: () => Promise<void>;
  /** Asks for a folder of LaTeX files and opens it; rejects with an error code. */
  onOpenFolder?: () => Promise<void>;
  onRenamePaper: (docId: string, title: string) => Promise<void>;
  onRenameProject: (id: string, name: string) => Promise<void>;
  /** Deletes for good; asked for in the row first. */
  onDeletePaper: (docId: string) => Promise<void>;
  onDeleteProject: (id: string) => Promise<void>;
  /** A paper's translations to and from an XLIFF file, in its row's actions. */
  xliff?: XliffApi;
  /** A paper's translations changed from an XLIFF file. */
  onXliffRead?: (docId: string) => void;
}

/** The papers in the library and the way to add one, then the LaTeX projects and the way to
 *  start one. Rendered inside a `SidePanel`. */
export function LibraryPanel({
  papers,
  selected,
  onSelect,
  onAdd,
  adding,
  projects,
  project,
  onProject,
  onNewProject,
  onOpenTex,
  onOpenFolder,
  onRenamePaper,
  onRenameProject,
  onDeletePaper,
  onDeleteProject,
  xliff,
  onXliffRead,
}: Props) {
  const { t } = useTranslation();
  const [texError, setTexError] = useState<string | null>(null);
  const open = (from: () => Promise<void>) => {
    setTexError(null);
    from().catch((e: unknown) => setTexError(texErrorText(t, String(e))));
  };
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
            <Editable
              key={paper.doc_id}
              name={paper.title}
              question={
                paper.translated_blocks > 0
                  ? t("sidebar.deletePaperTranslated", { count: paper.translated_blocks })
                  : t("sidebar.deletePaper")
              }
              onRename={(title) => onRenamePaper(paper.doc_id, title)}
              onDelete={() => onDeletePaper(paper.doc_id)}
              more={
                xliff && (
                  <XliffActions
                    docId={paper.doc_id}
                    title={paper.title}
                    api={xliff}
                    onRead={() => onXliffRead?.(paper.doc_id)}
                  />
                )
              }
            >
              <button
                type="button"
                className={paper.doc_id === selected ? "side-item paper on" : "side-item paper"}
                aria-current={paper.doc_id === selected || undefined}
                title={t("sidebar.progress", {
                  done: paper.translated_blocks,
                  total: paper.translatable_blocks,
                })}
                onClick={() => onSelect(paper.doc_id)}
              >
                <span className="paper-text">
                  <span className="paper-title">{paper.title}</span>
                  {paper.authors.length > 0 && (
                    <span className="paper-meta">
                      {paper.authors.length > 1
                        ? t("sidebar.authors", {
                            first: paper.authors[0],
                            count: paper.authors.length - 1,
                          })
                        : paper.authors[0]}
                    </span>
                  )}
                </span>
                <ProgressMark done={paper.translated_blocks} total={paper.translatable_blocks} />
              </button>
            </Editable>
          ))}
        </ul>
      )}
      <div className="sub-label with-action">
        <span>{t("projects.label")}</span>
        <span className="sub-actions">
          {(onOpenTex || onOpenFolder) && (
            <OpenMenu
              onTex={onOpenTex && (() => open(onOpenTex))}
              onFolder={onOpenFolder && (() => open(onOpenFolder))}
            />
          )}
          <button
            type="button"
            className="ibtn"
            aria-label={t("projects.new")}
            title={t("projects.new")}
            onClick={onNewProject}
          >
            <Icon name="plus" size={14} />
          </button>
        </span>
      </div>
      {texError && (
        <p className="error" role="alert">
          {texError}
        </p>
      )}
      {projects.status === "failed" && (
        <p className="muted">{t("projects.loadFailed", { message: projects.message })}</p>
      )}
      {projects.status === "done" && projects.value.length === 0 && (
        <p className="muted">{t("projects.empty")}</p>
      )}
      {projects.status === "done" && (
        <ul className="side-list">
          {projects.value.map((p) => (
            <Editable
              key={p.id}
              name={p.name}
              question={
                p.folder ? t("projects.deleteAskFolder", { folder: p.folder }) : t("projects.deleteAsk")
              }
              onRename={(name) => onRenameProject(p.id, name)}
              onDelete={() => onDeleteProject(p.id)}
            >
              <button
                type="button"
                className={p.id === project ? "side-item on" : "side-item"}
                aria-current={p.id === project || undefined}
                onClick={() => onProject(p.id)}
                title={p.folder ?? undefined}
              >
                <Icon name={p.folder ? "folder" : "tex"} size={14} />
                <span className="side-name">{p.name}</span>
                {p.disk_original && <PairMark />}
              </button>
            </Editable>
          ))}
        </ul>
      )}
    </>
  );
}

/** The folder button of the Projects heading and its menu of what to open from the machine. */
function OpenMenu({ onTex, onFolder }: { onTex?: () => void; onFolder?: () => void }) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const wrap = useRef<HTMLSpanElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const close = useCallback(() => {
    setOpen(false);
    button.current?.focus();
  }, []);
  return (
    <span className="menu-wrap" ref={wrap}>
      <button
        ref={button}
        type="button"
        className="ibtn"
        aria-label={t("projects.open")}
        title={t("projects.open")}
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={() => setOpen((on) => !on)}
      >
        <Icon name="folder" size={14} />
      </button>
      {open && (
        <OpenMenuItems
          area={wrap}
          onClose={close}
          items={[
            { label: t("projects.openTex"), run: onTex },
            { label: t("projects.openFolder"), run: onFolder },
          ]}
        />
      )}
    </span>
  );
}

function OpenMenuItems({
  area,
  onClose,
  items,
}: {
  area: React.RefObject<HTMLSpanElement | null>;
  onClose: () => void;
  items: { label: string; run?: () => void }[];
}) {
  const menu = useRef<HTMLDivElement>(null);
  useDismiss(area, onClose);
  const buttons = () => Array.from(menu.current?.querySelectorAll("button") ?? []);
  useEffect(() => {
    menu.current?.querySelector("button")?.focus();
  }, []);
  return (
    <div
      className="menu"
      role="menu"
      ref={menu}
      onKeyDown={(e) => {
        if (e.key === "Tab") return onClose();
        if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
        e.preventDefault();
        const all = buttons();
        const at = all.indexOf(document.activeElement as HTMLButtonElement);
        all[(at + (e.key === "ArrowDown" ? 1 : -1) + all.length) % all.length]?.focus();
      }}
    >
      {items.map(
        ({ label, run }) =>
          run && (
            <button
              key={label}
              type="button"
              role="menuitem"
              onClick={() => {
                onClose();
                run();
              }}
            >
              {label}
            </button>
          ),
      )}
    </div>
  );
}

/** A row with a "more" button; rename and delete open under the row, delete asks first. */
function Editable({
  name,
  question,
  onRename,
  onDelete,
  more,
  children,
}: {
  name: string;
  question: string;
  onRename: (name: string) => Promise<void>;
  onDelete: () => Promise<void>;
  /** Other actions, under rename and delete. */
  more?: ReactNode;
  children: ReactNode;
}) {
  const { t } = useTranslation();
  const [open, setOpen] = useState<"actions" | "rename" | "delete" | null>(null);
  const [text, setText] = useState(name);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const show = (next: typeof open) => {
    setOpen(next);
    setError(null);
  };
  const run = (work: Promise<void>) => {
    setBusy(true);
    setError(null);
    work.then(
      () => {
        setBusy(false);
        setOpen(null);
      },
      (e: unknown) => {
        setBusy(false);
        setError(String(e));
      },
    );
  };
  /** Double-click or F2: the name field, unless it is already open (keeping what was typed). */
  const rename = () => {
    if (open === "rename") return;
    setText(name);
    show("rename");
  };
  const cancel = (
    <button type="button" className="tbtn ghost" onClick={() => show(null)}>
      {t("files.cancel")}
    </button>
  );
  return (
    <li>
      <div
        className="side-row"
        onDoubleClick={(e) => {
          // Not on the more button itself: two quick clicks there open and close its menu.
          if (!(e.target as HTMLElement).closest(".ibtn")) rename();
        }}
        onKeyDown={(e) => {
          if (e.key !== "F2") return;
          e.preventDefault();
          rename();
        }}
      >
        {children}
        <Tooltip content={t("sidebar.moreShort")} shortcut="F2">
          <button
            type="button"
            className="ibtn"
            aria-label={t("sidebar.more", { name })}
            aria-expanded={open !== null}
            onClick={() => show(open ? null : "actions")}
          >
            <Icon name="more" size={16} />
          </button>
        </Tooltip>
      </div>
      {open && (
        <div
          className="side-edit"
          role="group"
          aria-label={t("sidebar.more", { name })}
          onKeyDown={(e) => {
            if (e.key !== "Escape") return;
            e.stopPropagation();
            show(null);
          }}
        >
          {open === "actions" && (
            <div className="confirm-actions">
              <button
                type="button"
                className="tbtn"
                autoFocus
                onClick={() => {
                  setText(name);
                  show("rename");
                }}
              >
                <Icon name="edit" size={13} /> {t("sidebar.rename")}
              </button>
              <button type="button" className="tbtn" onClick={() => show("delete")}>
                <Icon name="x" size={13} /> {t("files.deleteShort")}
              </button>
            </div>
          )}
          {open === "actions" && more}
          {open === "rename" && (
            <form
              onSubmit={(e) => {
                e.preventDefault();
                if (text.trim() !== "" && !busy) run(onRename(text.trim()));
              }}
            >
              <input
                className="input"
                aria-label={t("sidebar.newName")}
                autoFocus
                value={text}
                onChange={(e) => setText(e.target.value)}
              />
              <div className="confirm-actions">
                <button type="submit" className="tbtn solid" disabled={busy || text.trim() === ""}>
                  {t("settings.save")}
                </button>
                {cancel}
              </div>
            </form>
          )}
          {open === "delete" && (
            <>
              <p>{question}</p>
              <div className="confirm-actions">
                <button
                  type="button"
                  className="tbtn solid"
                  disabled={busy}
                  onClick={() => run(onDelete())}
                >
                  {t("files.deleteShort")}
                </button>
                {cancel}
              </div>
            </>
          )}
          {error && (
            <p className="error" role="alert">
              {error === "busy" ? t("sidebar.busy") : t("sidebar.changeFailed", { message: error })}
            </p>
          )}
        </div>
      )}
    </li>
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
