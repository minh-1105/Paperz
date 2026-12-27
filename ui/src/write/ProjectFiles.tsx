import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { TFunction } from "i18next";
import type { FileEntry } from "../api/generated";
import { Icon } from "../shell/icons";
import type { AsyncState } from "../useAsync";
import type { OutlineItem } from "./outline";
import { parentDirs } from "./projectState";

interface Props {
  tree: AsyncState<FileEntry[]>;
  /** Expanded folders. */
  open: string[];
  onToggle: (dir: string) => void;
  /** The file in the editor, and whether it has unsaved edits. */
  file: string | null;
  dirty: boolean;
  onOpen: (path: string) => void;
  /** Each action rejects with the command's error (a code or a message). */
  onNewFile: (path: string) => Promise<void>;
  onNewDir: (path: string) => Promise<void>;
  /** Asks for a file on the machine and copies it into `dir` ("" = the project folder). */
  onUpload: (dir: string) => Promise<void>;
  onRename: (from: string, to: string) => Promise<void>;
  onDelete: (path: string) => Promise<void>;
  outline: OutlineItem[];
  onGoto: (line: number) => void;
}

const nameOf = (path: string) => path.slice(path.lastIndexOf("/") + 1);
const dirOf = (path: string) => (path.includes("/") ? path.slice(0, path.lastIndexOf("/")) : "");
const join = (dir: string, name: string) => (dir ? `${dir}/${name}` : name);

/** A file command's error in the user's language. */
export function fileError(error: string, t: TFunction): string {
  switch (error) {
    case "invalid_path":
      return t("files.invalidPath");
    case "exists":
      return t("files.exists");
    case "not_found":
      return t("files.notFound");
    default:
      return t("files.failed", { message: error });
  }
}

type Editing =
  | { kind: "newFile" | "newDir"; dir: string }
  | { kind: "rename"; path: string }
  | { kind: "delete"; path: string };

/** The open project's files and folders, with what can be done to them, and the outline of
 *  the open file. Rendered inside a `SidePanel` in write mode. */
export function ProjectFiles(props: Props) {
  const { t } = useTranslation();
  const { tree, open, file, dirty } = props;
  // The folder new files and uploads go to: the last folder clicked, or the open file's.
  const [dir, setDir] = useState<string>(() => (file ? dirOf(file) : ""));
  const [editing, setEditing] = useState<Editing | null>(null);
  const [error, setError] = useState<{ at: string; message: string } | null>(null);

  const run = (at: string, action: Promise<void>) => {
    setError(null);
    action.then(
      () => setEditing(null),
      (e: unknown) => setError({ at, message: fileError(String(e), t) }),
    );
  };
  /** Starts a new file or folder in the target folder, opening it so the name field shows. */
  const startCreate = (kind: "newFile" | "newDir") => {
    if (dir && !open.includes(dir)) props.onToggle(dir);
    setError(null);
    setEditing({ kind, dir });
  };
  const cancel = () => {
    setEditing(null);
    setError(null);
  };

  const entries = tree.status === "done" ? tree.value : [];
  const visible = entries.filter((e) => parentDirs(e.path).every((d) => open.includes(d)));
  const errorAt = (at: string) =>
    error?.at === at && (
      <p className="file-error" role="alert">
        {error.message}
      </p>
    );

  const nameInput = (label: string, initial: string, submit: (name: string) => void) => (
    <input
      className="file-input"
      aria-label={label}
      defaultValue={initial}
      autoFocus
      onFocus={(e) => {
        const dot = initial.lastIndexOf(".");
        e.target.setSelectionRange(0, dot > 0 ? dot : initial.length);
      }}
      onKeyDown={(e) => {
        if (e.key === "Enter") {
          const name = e.currentTarget.value.trim();
          if (name) submit(name);
        } else if (e.key === "Escape") {
          e.stopPropagation();
          cancel();
        }
      }}
    />
  );

  const creating = editing && (editing.kind === "newFile" || editing.kind === "newDir") ? editing : null;
  const createRow = creating && (
    <li style={{ paddingLeft: depthPad(creating.dir ? creating.dir.split("/").length : 0) }}>
      {nameInput(
        t(creating.kind === "newFile" ? "files.newFileName" : "files.newDirName"),
        "",
        (name) => {
          const path = join(creating.dir, name);
          run("create", creating.kind === "newFile" ? props.onNewFile(path) : props.onNewDir(path));
        },
      )}
      {errorAt("create")}
    </li>
  );

  return (
    <>
      <div className="side-tools">
        <button
          type="button"
          className="ibtn"
          aria-label={t("files.newFile")}
          title={t("files.newFile")}
          onClick={() => startCreate("newFile")}
        >
          <Icon name="fileAdd" size={15} />
        </button>
        <button
          type="button"
          className="ibtn"
          aria-label={t("files.newDir")}
          title={t("files.newDir")}
          onClick={() => startCreate("newDir")}
        >
          <Icon name="folder" size={15} />
        </button>
        <button
          type="button"
          className="ibtn"
          aria-label={t("files.upload")}
          title={t("files.upload")}
          onClick={() => run("upload", props.onUpload(dir))}
        >
          <Icon name="upload" size={15} />
        </button>
        <span className="file-target" title={t("files.target")}>
          {dir ? `${dir}/` : t("files.root")}
        </span>
      </div>
      {errorAt("upload")}
      {tree.status === "failed" && (
        <p className="muted">{t("files.loadFailed", { message: tree.message })}</p>
      )}
      {tree.status === "done" && entries.length === 0 && !creating && (
        <p className="muted">{t("files.empty")}</p>
      )}
      <ul className="tree">
        {creating && creating.dir === "" && createRow}
        {visible.map((entry) => {
          const isDir = entry.kind === "dir";
          const depth = entry.path.split("/").length - 1;
          const expanded = isDir && open.includes(entry.path);
          const renaming = editing?.kind === "rename" && editing.path === entry.path;
          const deleting = editing?.kind === "delete" && editing.path === entry.path;
          const name = nameOf(entry.path);
          return (
            <li key={entry.path} data-path={entry.path}>
              <div className="tree-row" style={{ paddingLeft: depthPad(depth) }}>
                {renaming ? (
                  nameInput(t("files.renameTo", { name }), name, (next) =>
                    run(entry.path, props.onRename(entry.path, join(dirOf(entry.path), next))),
                  )
                ) : (
                  <button
                    type="button"
                    className="tree-item"
                    aria-pressed={!isDir && entry.path === file}
                    aria-expanded={isDir ? expanded : undefined}
                    onClick={() => {
                      if (isDir) {
                        setDir(entry.path);
                        props.onToggle(entry.path);
                      } else {
                        setDir(dirOf(entry.path));
                        props.onOpen(entry.path);
                      }
                    }}
                  >
                    {isDir ? (
                      <span className={expanded ? "chev open" : "chev"} aria-hidden>
                        <Icon name="chevron" size={12} />
                      </span>
                    ) : (
                      <span className="chev" aria-hidden />
                    )}
                    <Icon name={isDir ? "folder" : name.endsWith(".tex") ? "tex" : "files"} size={14} />
                    <span className="t">{name}</span>
                    {!isDir && entry.path === file && dirty && (
                      <span className="unsaved" role="img" aria-label={t("files.unsaved")}>
                        •
                      </span>
                    )}
                  </button>
                )}
                {!renaming && !deleting && (
                  <span className="tree-acts">
                    <button
                      type="button"
                      className="ibtn"
                      aria-label={t("files.rename", { name })}
                      title={t("files.renameShort")}
                      onClick={() => setEditing({ kind: "rename", path: entry.path })}
                    >
                      <Icon name="edit" size={13} />
                    </button>
                    <button
                      type="button"
                      className="ibtn"
                      aria-label={t("files.delete", { name })}
                      title={t("files.deleteShort")}
                      onClick={() => setEditing({ kind: "delete", path: entry.path })}
                    >
                      <Icon name="x" size={13} />
                    </button>
                  </span>
                )}
              </div>
              {deleting && (
                <div className="notice confirm inline file-confirm" role="group" aria-label={t("files.deleteTitle")}>
                  <p>{t(isDir ? "files.deleteDirAsk" : "files.deleteAsk", { name })}</p>
                  <div className="confirm-actions">
                    <button
                      type="button"
                      className="tbtn solid"
                      onClick={() => run(entry.path, props.onDelete(entry.path))}
                    >
                      {t("files.deleteShort")}
                    </button>
                    <button type="button" className="tbtn ghost" onClick={cancel}>
                      {t("files.cancel")}
                    </button>
                  </div>
                </div>
              )}
              {errorAt(entry.path)}
              {isDir && expanded && creating?.dir === entry.path && <ul className="tree">{createRow}</ul>}
            </li>
          );
        })}
      </ul>
      {props.outline.length > 0 && (
        <>
          <div className="sub-label">{t("files.outline")}</div>
          <ul className="tree outline">
            {props.outline.map((item) => (
              <li key={`${item.line}`}>
                <button
                  type="button"
                  className="tree-item"
                  style={{ paddingLeft: depthPad(Math.max(0, item.level - 2)) }}
                  onClick={() => props.onGoto(item.line)}
                >
                  <span className="t">{item.title || "…"}</span>
                </button>
              </li>
            ))}
          </ul>
        </>
      )}
    </>
  );
}

function depthPad(depth: number): string {
  return `${4 + depth * 14}px`;
}
