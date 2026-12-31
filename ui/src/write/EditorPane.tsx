import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { readProjectFile } from "../api/commands";
import { Blank } from "../shell/Blank";
import { LatexEditor } from "./LatexEditor";
import { VisualView } from "./VisualView";
import type { OpenFile } from "./useOpenFile";

interface Props {
  projectId: string;
  path: string | null;
  file: OpenFile;
  /** Moves to a line of file `path`; ignored for other files. */
  gotoLine?: { path: string; line: number; seq: number };
  /** Ctrl+Enter. */
  onCompile?: () => void;
  /** Lines of this file with compile errors. */
  marks?: number[];
  onCursor?: (line: number) => void;
  /** "Trực quan" (for .tex files) instead of the code. */
  visual?: boolean;
  /** In the visual view, a block was clicked. */
  onLine?: (line: number) => void;
  /** The file is the original's: it opens read-only, so it is never unsaved. */
  readOnly?: boolean;
  /** The project's main file: its `\newcommand`s are suggested in the other files. */
  mainFile?: string | null;
}

const noChange = () => {};

/** The text of the project's main file while another file is open; "" when it is the open
 *  file, or cannot be read. Read again when the open file changes. */
function useMainText(projectId: string, mainFile: string | null, path: string | null): string {
  const [text, setText] = useState({ key: "", value: "" });
  const key = `${projectId}/${mainFile ?? ""}/${path ?? ""}`;
  const wanted = mainFile && path && mainFile !== path ? mainFile : null;
  useEffect(() => {
    if (!wanted) return;
    let live = true;
    readProjectFile(projectId, wanted).then(
      (value) => live && setText({ key, value }),
      () => live && setText({ key, value: "" }),
    );
    return () => {
      live = false;
    };
  }, [projectId, wanted, key]);
  return wanted && text.key === key ? text.value : "";
}

/** The open file in the editor, or why it is not there. */
export function EditorPane({
  projectId,
  path,
  file,
  gotoLine,
  onCompile,
  marks,
  onCursor,
  visual = false,
  onLine,
  readOnly = false,
  mainFile = null,
}: Props) {
  const { t } = useTranslation();
  const mainText = useMainText(projectId, mainFile, path);
  if (!path) return <Blank icon="files" title={t("write.pickFile")} />;
  const { text } = file;
  if (text.status === "loading") return null;
  if (text.status === "failed") {
    const known: Record<string, string> = { not_text: "files.notText", too_large: "files.tooLarge" };
    const key = known[text.message];
    return (
      <p className="muted center">
        {key ? t(key) : t("files.loadFailed", { message: text.message })}
      </p>
    );
  }
  if (visual && path.endsWith(".tex")) {
    return (
      <div className="editor-pane">
        <VisualView text={file.current ?? text.value} label={path} onLine={(line) => onLine?.(line)} />
      </div>
    );
  }
  return (
    <div className="editor-pane">
      {file.saveError && (
        <p className="notice" role="alert">
          {file.saveError === "read_only"
            ? t("files.saveReadOnly")
            : t("files.saveFailed", { message: file.saveError })}
        </p>
      )}
      {readOnly && <p className="muted editor-note">{t("files.readOnlyFile")}</p>}
      <LatexEditor
        key={`${projectId}/${path}/${readOnly ? "ro" : "rw"}`}
        value={text.value}
        readOnly={readOnly}
        onChange={readOnly ? noChange : file.edit}
        onSave={() => void file.save()}
        gotoLine={gotoLine?.path === path ? gotoLine : undefined}
        onCompile={onCompile}
        marks={marks}
        onCursor={onCursor}
        label={path}
        otherText={mainText}
      />
    </div>
  );
}
