import { useTranslation } from "react-i18next";
import { Blank } from "../shell/Blank";
import { projectErrorText } from "./NewProject";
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
}

const noChange = () => {};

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
}: Props) {
  const { t } = useTranslation();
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
          {t("files.saveFailed", {
            message: file.saveError === "read_only" ? projectErrorText(t, file.saveError) : file.saveError,
          })}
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
      />
    </div>
  );
}
