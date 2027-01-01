import { useEffect, useRef, type CSSProperties } from "react";
import { useTranslation } from "react-i18next";
import { Compartment, EditorState, RangeSet, StateEffect, StateField, type Text } from "@codemirror/state";
import {
  EditorView,
  GutterMarker,
  drawSelection,
  gutter,
  highlightActiveLine,
  highlightActiveLineGutter,
  keymap,
  lineNumbers,
} from "@codemirror/view";
import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import { bracketMatching, foldGutter, foldKeymap, indentOnInput } from "@codemirror/language";
import { highlightSelectionMatches, search, searchKeymap } from "@codemirror/search";
import { latexSupport } from "./latexLanguage";
import { latexAutocomplete } from "./latexCompletion";
import { latexClosing } from "./latexClosing";
import { NO_SOURCES, type ProjectSources } from "./projectSources";
import { mathPreview } from "./mathPreview";
import { setMathPreview, useMathPreview } from "./mathPreviewSetting";
import { useEditorFontSize } from "./editorFontSetting";

/** Marks the lines the last compile reported errors on, in a gutter of their own. */
const setMarks = StateEffect.define<number[]>();

class ErrorMarker extends GutterMarker {
  elementClass = "cm-error-mark";
  toDOM() {
    const mark = document.createElement("span");
    mark.setAttribute("aria-hidden", "true");
    return mark;
  }
}
const errorMarker = new ErrorMarker();
const NO_MARKS: number[] = [];

function markSet(doc: Text, lines: number[]): RangeSet<GutterMarker> {
  const valid = [...new Set(lines)].filter((n) => n >= 1 && n <= doc.lines).sort((a, b) => a - b);
  return RangeSet.of(valid.map((n) => errorMarker.range(doc.line(n).from)));
}

const marksField = StateField.define<RangeSet<GutterMarker>>({
  create: () => RangeSet.empty,
  update(marks, tr) {
    for (const effect of tr.effects) {
      if (effect.is(setMarks)) return markSet(tr.state.doc, effect.value);
    }
    return marks.map(tr.changes);
  },
});

/** The lines (from 1) marked in `state`; for tests. */
export function markedLines(state: EditorState): number[] {
  const lines: number[] = [];
  state.field(marksField, false)?.between(0, state.doc.length, (from) => {
    lines.push(state.doc.lineAt(from).number);
  });
  return lines;
}

const errorGutter = [
  marksField,
  gutter({
    class: "cm-error-gutter",
    markers: (view) => view.state.field(marksField),
    initialSpacer: () => errorMarker,
  }),
];

interface Props {
  /** The text when the editor opens; later changes of this prop are ignored (the parent
   *  remounts the editor, keyed by file, to open another file). */
  value: string;
  onChange: (text: string) => void;
  onSave: () => void;
  /** Ctrl+Enter. */
  onCompile?: () => void;
  /** The line (from 1) the cursor moved to. */
  onCursor?: (line: number) => void;
  /** Lines (from 1) with compile errors, marked with a hatched gutter. */
  marks?: number[];
  /** Moves the cursor to a line and scrolls to it; a new `seq` does it again. */
  gotoLine?: { line: number; seq: number };
  /** The file's name, for screen readers. */
  label: string;
  /** No change gets in (the original's file of a pair); it can still be read and searched.
   *  Read when the editor opens, as `value` is. */
  readOnly?: boolean;
  /** The other project files, whose definitions, labels, citation keys and paths are
   *  suggested; a later value is used the next time the list opens. */
  project?: ProjectSources;
}

/** The LaTeX source editor (CodeMirror 6): line numbers that follow wrapped lines, undo,
 *  search and replace (Ctrl+F), bracket matching, folding of environments, suggestions of
 *  commands (after `\`, or Ctrl+Space) and of labels, keys and paths inside braces, a preview
 *  of the math at the cursor, closing pairs and `\end{…}` after Enter; Ctrl+S saves,
 *  Ctrl+Enter compiles. */
export function LatexEditor({
  value,
  onChange,
  onSave,
  onCompile,
  onCursor,
  marks = NO_MARKS,
  gotoLine,
  label,
  readOnly = false,
  project = NO_SOURCES,
}: Props) {
  const { t } = useTranslation();
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  const preview = useMathPreview();
  const font = useEditorFontSize();
  // One per editor: holds the math preview, or nothing when it is turned off.
  const previewSlot = useRef(new Compartment());
  const previewExtension = (on: boolean) =>
    on
      ? mathPreview({
          off: t("write.preview.off"),
          label: t("write.preview.label"),
          onOff: () => setMathPreview(false),
        })
      : [];
  // The latest callbacks, read by the editor's listeners.
  const handlers = useRef({ onChange, onSave, onCompile, onCursor, project });
  useEffect(() => {
    handlers.current = { onChange, onSave, onCompile, onCursor, project };
  });

  useEffect(() => {
    if (!host.current) return;
    const editor = new EditorView({
      parent: host.current,
      state: EditorState.create({
        doc: value,
        extensions: [
          errorGutter,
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
          previewSlot.current.of(previewExtension(preview.on)),
          readOnly ? [] : latexClosing(),
          readOnly
            ? []
            : latexAutocomplete({
                describe: (key) => t(`write.cmd.${key}`),
                kindMark: (kind) => t(`write.complete.${kind}`),
                args: (count) => t("write.complete.args", { count }),
                project: () => handlers.current.project,
              }),
          EditorState.phrases.of({ Completions: t("write.complete.label") }),
          keymap.of([
            {
              key: "Mod-s",
              preventDefault: true,
              run: () => {
                handlers.current.onSave();
                return true;
              },
            },
            {
              key: "Mod-Enter",
              preventDefault: true,
              run: () => {
                handlers.current.onCompile?.();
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
            if (update.selectionSet || update.docChanged) {
              const head = update.state.selection.main.head;
              handlers.current.onCursor?.(update.state.doc.lineAt(head).number);
            }
          }),
          EditorView.contentAttributes.of({ "aria-label": t("write.editorOf", { name: label }) }),
          EditorState.readOnly.of(readOnly),
          // Also what the readOnly facet lets through: commands, a paste, a drop.
          EditorState.changeFilter.of(() => !readOnly),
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
    view.current?.dispatch({ effects: previewSlot.current.reconfigure(previewExtension(preview.on)) });
    // Only a change of the setting reconfigures; the labels are read then.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [preview.on]);

  useEffect(() => {
    // Line heights change with the size: measure again.
    view.current?.requestMeasure();
  }, [font.size]);

  const marksKey = marks.join(",");
  useEffect(() => {
    view.current?.dispatch({ effects: setMarks.of(marks) });
    // `marksKey` stands for `marks`: a new array with the same lines changes nothing.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [marksKey]);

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

  return (
    <div className="latex-editor" ref={host} style={{ "--editor-font-size": `${font.size}px` } as CSSProperties} />
  );
}
