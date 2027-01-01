import { useEffect, useRef, type CSSProperties } from "react";
import { useTranslation } from "react-i18next";
import { Compartment, EditorState, RangeSet, StateEffect, StateField, type Range, type Text } from "@codemirror/state";
import {
  Decoration,
  EditorView,
  GutterMarker,
  WidgetType,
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
import type { ErrorMark } from "./compileMarks";

export type { ErrorMark };

/** Marks the lines the last compile reported errors on, in a gutter of their own, and writes
 *  the messages at the end of those lines. */
const setMarks = StateEffect.define<ErrorMark[]>();

/** A marked line's gutter mark, holding what the errors on it say. */
class ErrorMarker extends GutterMarker {
  elementClass = "cm-error-mark";
  constructor(readonly message: string) {
    super();
  }
  eq(other: GutterMarker): boolean {
    return other instanceof ErrorMarker && other.message === this.message;
  }
  toDOM() {
    const mark = document.createElement("span");
    mark.setAttribute("aria-hidden", "true");
    return mark;
  }
}
const spacerMarker = new ErrorMarker("");
const NO_MARKS: ErrorMark[] = [];

function markSet(doc: Text, marks: ErrorMark[]): RangeSet<GutterMarker> {
  const byLine = new Map<number, string[]>();
  for (const { line, message } of marks) {
    if (line < 1 || line > doc.lines) continue;
    const said = byLine.get(line) ?? [];
    if (!said.includes(message)) said.push(message);
    byLine.set(line, said);
  }
  const lines = [...byLine.keys()].sort((a, b) => a - b);
  return RangeSet.of(lines.map((n) => new ErrorMarker((byLine.get(n) ?? []).join(" · ")).range(doc.line(n).from)));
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

/** What the errors on a line say, after its text: the log's error square, then the words,
 *  cut with an ellipsis when long and given in full as the title. */
class ErrorNote extends WidgetType {
  constructor(
    readonly message: string,
    readonly label: string,
  ) {
    super();
  }
  eq(other: ErrorNote): boolean {
    return other.message === this.message && other.label === this.label;
  }
  toDOM() {
    const note = document.createElement("span");
    note.className = "cm-error-note";
    note.title = this.message;
    const mark = document.createElement("span");
    mark.className = "cm-error-note-mark";
    mark.setAttribute("aria-hidden", "true");
    const label = document.createElement("span");
    label.className = "sr";
    label.textContent = `${this.label}: `;
    note.append(mark, label, this.message);
    return note;
  }
  ignoreEvent() {
    return false;
  }
}

function errorNotes(label: string) {
  return EditorView.decorations.compute([marksField], (state) => {
    const notes: Range<Decoration>[] = [];
    state.field(marksField).between(0, state.doc.length, (from, _to, marker) => {
      if (!(marker instanceof ErrorMarker)) return;
      const end = state.doc.lineAt(from).to;
      notes.push(Decoration.widget({ widget: new ErrorNote(marker.message, label), side: 1 }).range(end));
    });
    return Decoration.set(notes, true);
  });
}

function errorGutter(label: string) {
  return [
    marksField,
    gutter({
      class: "cm-error-gutter",
      markers: (view) => view.state.field(marksField),
      initialSpacer: () => spacerMarker,
    }),
    errorNotes(label),
  ];
}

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
  /** Compile errors on lines (from 1) of this file: a hatched gutter mark, and the message at
   *  the end of the line. */
  marks?: ErrorMark[];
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
          project: () => handlers.current.project,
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
          errorGutter(t("write.errorNote")),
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

  const marksKey = JSON.stringify(marks);
  useEffect(() => {
    view.current?.dispatch({ effects: setMarks.of(marks) });
    // `marksKey` stands for `marks`: a new array with the same marks changes nothing.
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
