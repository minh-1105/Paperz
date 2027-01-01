import { useTranslation } from "react-i18next";
import type { FileEntry } from "../api/generated";
import { Blank } from "../shell/Blank";
import { LatexEditor } from "./LatexEditor";
import { VisualView } from "./VisualView";
import type { OpenFile } from "./useOpenFile";
import type { ErrorMark } from "./compileMarks";
import { useProjectSources } from "./projectSources";

interface Props {
  projectId: string;
  path: string | null;
  file: OpenFile;
  /** Moves to a line of file `path`; ignored for other files. */
  gotoLine?: { path: string; line: number; seq: number };
  /** Ctrl+Enter. */
  onCompile?: () => void;
  /** Compile errors on lines of this file. */
  marks?: ErrorMark[];
  onCursor?: (line: number) => void;
  /** "Trực quan" (for .tex files) instead of the code. */
  visual?: boolean;
  /** In the visual view, a block was clicked. */
  onLine?: (line: number) => void;
  /** The file is the original's: it opens read-only, so it is never unsaved. */
  readOnly?: boolean;
  /** The project's files, as last listed: their labels, citation keys, images and
   *  definitions are suggested. */
  tree?: FileEntry[];
}

const noChange = () => {};
const NO_ENTRIES: FileEntry[] = [];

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
  tree = NO_ENTRIES,
}: Props) {
  const { t } = useTranslation();
  // Only an editable .tex file in code view gets suggestions: no reads for anything else.
  const suggests = path !== null && path.endsWith(".tex") && !visual && !readOnly;
  const sources = useProjectSources(projectId, suggests ? tree : NO_ENTRIES, path);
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
        project={sources}
      />
    </div>
  );
}
