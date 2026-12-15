import { useTranslation } from "react-i18next";
import { LatexEditor } from "./LatexEditor";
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
}

/** The open file in the editor, or why it is not there. */
export function EditorPane({ projectId, path, file, gotoLine, onCompile, marks, onCursor }: Props) {
  const { t } = useTranslation();
  if (!path) return <p className="muted center">{t("write.pickFile")}</p>;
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
  return (
    <div className="editor-pane">
      {file.saveError && (
        <p className="notice" role="alert">
          {t("files.saveFailed", { message: file.saveError })}
        </p>
      )}
      <LatexEditor
        key={`${projectId}/${path}`}
        value={text.value}
        onChange={file.edit}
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
