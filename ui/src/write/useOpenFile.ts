import { useState } from "react";
import { useAsync, type AsyncState } from "../useAsync";

/** Reading and writing a project's text files; App passes the Tauri commands. */
export interface FileApi {
  read: (projectId: string, path: string) => Promise<string>;
  write: (projectId: string, path: string, text: string) => Promise<void>;
}

export interface OpenFile {
  /** The file's text as loaded: `failed` carries `not_text`, `too_large` or a message. */
  text: AsyncState<string>;
  /** The text in the editor (with unsaved edits); `null` while nothing is loaded. */
  current: string | null;
  /** The open file has edits not saved yet. */
  dirty: boolean;
  /** Why the last save failed, if it did. */
  saveError: string | null;
  edit: (text: string) => void;
  /** Saves the open file if it has edits; resolves `false` when that failed. */
  save: () => Promise<boolean>;
  /** Opens `path` (`null` closes), saving the open file first; if that save fails, the
   *  file stays open and this resolves `false`. */
  open: (path: string | null) => Promise<boolean>;
  /** Closes the open file without saving (it was deleted). */
  discard: () => void;
}

/** The file open in the editor of project `projectId`. Its path lives with the rest of the
 *  project state (`path`, `setPath`); this hook keeps the text and the unsaved edits. */
export function useOpenFile(
  api: FileApi,
  projectId: string | null,
  path: string | null,
  setPath: (path: string | null) => void,
): OpenFile {
  const key = `${projectId ?? ""}/${path ?? ""}`;
  const [text] = useAsync(
    () => (projectId && path ? api.read(projectId, path) : Promise.resolve("")),
    `file:${key}`,
  );
  // The editor's text and the text last saved, each for the file it belongs to.
  const [draft, setDraft] = useState<{ key: string; text: string } | null>(null);
  const [saved, setSaved] = useState<{ key: string; text: string } | null>(null);
  const [saveError, setSaveError] = useState<string | null>(null);

  const base = saved?.key === key ? saved.text : text.status === "done" ? text.value : null;
  const current = draft?.key === key ? draft.text : null;
  const dirty = current !== null && base !== null && current !== base;

  const save = (): Promise<boolean> => {
    if (!dirty || !projectId || !path || current === null) return Promise.resolve(true);
    return api.write(projectId, path, current).then(
      () => {
        setSaved({ key, text: current });
        setSaveError(null);
        return true;
      },
      (e: unknown) => {
        setSaveError(String(e));
        return false;
      },
    );
  };

  return {
    text,
    current: current ?? base,
    dirty,
    saveError,
    edit: (next) => setDraft({ key, text: next }),
    save,
    open: (next) =>
      save().then((ok) => {
        if (ok && next !== path) {
          setDraft(null);
          setSaved(null);
          setPath(next);
        }
        return ok;
      }),
    discard: () => {
      setDraft(null);
      setSaved(null);
      setSaveError(null);
      setPath(null);
    },
  };
}
