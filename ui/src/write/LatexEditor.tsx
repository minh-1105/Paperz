import { useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import { EditorState } from "@codemirror/state";
import {
  EditorView,
  drawSelection,
  highlightActiveLine,
  highlightActiveLineGutter,
  keymap,
  lineNumbers,
} from "@codemirror/view";
import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import { bracketMatching, foldGutter, foldKeymap, indentOnInput } from "@codemirror/language";
import { highlightSelectionMatches, search, searchKeymap } from "@codemirror/search";
import { latexSupport } from "./latexLanguage";

interface Props {
  /** The text when the editor opens; later changes of this prop are ignored (the parent
   *  remounts the editor, keyed by file, to open another file). */
  value: string;
  onChange: (text: string) => void;
  onSave: () => void;
  /** Moves the cursor to a line and scrolls to it; a new `seq` does it again. */
  gotoLine?: { line: number; seq: number };
  /** The file's name, for screen readers. */
  label: string;
}

/** The LaTeX source editor (CodeMirror 6): line numbers that follow wrapped lines, undo,
 *  search and replace (Ctrl+F), bracket matching, folding of environments; Ctrl+S saves. */
export function LatexEditor({ value, onChange, onSave, gotoLine, label }: Props) {
  const { t } = useTranslation();
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  // The latest callbacks, read by the editor's listeners.
  const handlers = useRef({ onChange, onSave });
  useEffect(() => {
    handlers.current = { onChange, onSave };
  });

  useEffect(() => {
    if (!host.current) return;
    const editor = new EditorView({
      parent: host.current,
      state: EditorState.create({
        doc: value,
        extensions: [
          lineNumbers(),
          highlightActiveLineGutter(),
          foldGutter(),
          history(),
          drawSelection(),
          indentOnInput(),
          bracketMatching(),
          highlightActiveLine(),
          highlightSelectionMatches(),
          search({ top: true }),
          EditorView.lineWrapping,
          latexSupport(),
          keymap.of([
            {
              key: "Mod-s",
              preventDefault: true,
              run: () => {
                handlers.current.onSave();
                return true;
              },
            },
            ...defaultKeymap,
            ...historyKeymap,
            ...searchKeymap,
            ...foldKeymap,
            indentWithTab,
          ]),
          EditorView.updateListener.of((update) => {
            if (update.docChanged) handlers.current.onChange(update.state.doc.toString());
          }),
          EditorView.contentAttributes.of({ "aria-label": t("write.editorOf", { name: label }) }),
        ],
      }),
    });
    view.current = editor;
    return () => {
      editor.destroy();
      view.current = null;
    };
    // One editor per file: the parent remounts this component to open another one.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    const editor = view.current;
    if (!editor || !gotoLine) return;
    const n = Math.min(Math.max(1, gotoLine.line), editor.state.doc.lines);
    const line = editor.state.doc.line(n);
    editor.dispatch({
      selection: { anchor: line.from },
      effects: EditorView.scrollIntoView(line.from, { y: "center" }),
    });
    editor.focus();
  }, [gotoLine]);

  return <div className="latex-editor" ref={host} />;
}
