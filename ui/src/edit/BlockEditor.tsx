import { Extension } from "@tiptap/core";
import Document from "@tiptap/extension-document";
import Paragraph from "@tiptap/extension-paragraph";
import Text from "@tiptap/extension-text";
import { UndoRedo } from "@tiptap/extensions";
import { Fragment, Slice } from "@tiptap/pm/model";
import { EditorContent, useEditor } from "@tiptap/react";
import katex from "katex";
import { useState, type KeyboardEvent } from "react";
import { useTranslation } from "react-i18next";
import type { PlaceholderIssue, SectionView } from "../api/generated";
import { PlaceholderChip, formatMarkLabel, formatOf } from "../richText";
import { PlaceholderNode } from "./PlaceholderNode";
import { missingIds, toEditorDoc } from "./tokens";

export interface BlockEditorProps {
  /** `⟦…⟧` text to start from; "" for a unit without a translation. */
  initial: string;
  /** The unit's source text (heading, paragraph or caption), for the placeholders it needs. */
  source: string;
  view: Pick<SectionView, "placeholders" | "placeholder_text">;
  saving: boolean;
  /** Issues from the last refused save, shown under the editor. */
  issues: PlaceholderIssue[];
  onSave: (text: string) => void;
  onCancel: () => void;
}

/** One paragraph only: Enter does nothing. */
const SingleParagraph = Extension.create({
  name: "singleParagraph",
  addKeyboardShortcuts() {
    return { Enter: () => true, "Shift-Enter": () => true };
  },
});

/** Edits a translation in place. Placeholders are atoms (KaTeX or a label), so they can be
 *  removed whole but never broken; the ones the source has and the text lacks can be put back
 *  from the tray. Ctrl/Cmd+Enter saves, Escape cancels. */
export function BlockEditor({
  initial,
  source,
  view,
  saving,
  issues,
  onSave,
  onCancel,
}: BlockEditorProps) {
  const { t } = useTranslation();
  const [text, setText] = useState(initial);

  const render = (id: string, dom: HTMLElement) => {
    const placeholder = view.placeholders[id];
    const label = view.placeholder_text[id];
    const style = formatOf(id, view);
    if (style) {
      dom.classList.add("label", "format-mark");
      dom.textContent = formatMarkLabel(id, style);
    } else if (placeholder?.kind === "math_inline") {
      dom.classList.add("math");
      katex.render(placeholder.value, dom, { throwOnError: false });
    } else if (label !== undefined) {
      dom.classList.add("label");
      dom.textContent = label;
    } else {
      dom.textContent = `⟦${id}⟧`;
    }
  };

  const editor = useEditor({
    extensions: [
      Document,
      Paragraph,
      Text,
      UndoRedo,
      SingleParagraph,
      PlaceholderNode.configure({ render }),
    ],
    content: toEditorDoc(initial),
    autofocus: "end",
    editorProps: {
      attributes: { "aria-label": t("edit.label"), "aria-multiline": "false" },
      // Pasted text is plain; tokens in it become atoms.
      handlePaste: (pmView, event) => {
        const pasted = event.clipboardData?.getData("text/plain");
        if (pasted === undefined) return false;
        const { schema } = pmView.state;
        const inline = toEditorDoc(pasted.replace(/\r?\n/g, " ")).content[0].content ?? [];
        const nodes = inline.map((node) =>
          node.type === "text"
            ? schema.text(node.text)
            : schema.node("placeholder", { id: node.attrs.id }),
        );
        pmView.dispatch(pmView.state.tr.replaceSelection(new Slice(Fragment.from(nodes), 0, 0)));
        return true;
      },
    },
    // Atoms write their token (`PlaceholderNode.renderText`).
    onUpdate: ({ editor: e }) => setText(e.getText({ blockSeparator: "\n" })),
  });

  const missing = missingIds(source, text);
  const canSave = !saving && text.trim() !== "";
  const save = () => {
    if (canSave) onSave(text);
  };
  const insert = (id: string) => {
    editor?.chain().focus().insertContent({ type: "placeholder", attrs: { id } }).run();
  };
  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      onCancel();
    } else if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      e.stopPropagation();
      save();
    }
  };

  return (
    <div
      className="block-editor"
      onKeyDown={onKeyDown}
      onClick={(e) => e.stopPropagation()}
      onDoubleClick={(e) => e.stopPropagation()}
    >
      <EditorContent editor={editor} className="editor-box" />
      {missing.length > 0 && (
        <div className="tray" role="group" aria-label={t("edit.missing")}>
          <span className="tray-label">{t("edit.missing")}</span>
          {missing.map((id, i) => (
            <button
              key={`${id}-${i}`}
              type="button"
              className="atom-btn"
              title={t("edit.insert")}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => insert(id)}
            >
              <PlaceholderChip id={id} view={view} />
            </button>
          ))}
        </div>
      )}
      {issues.length > 0 && (
        <ul className="issues" role="alert">
          {issues.map((issue, i) => (
            <li key={i}>
              {t(`edit.issue.${issue.kind}`)}{" "}
              {issue.kind === "malformed" ? (
                <code>{issue.found}</code>
              ) : (
                <PlaceholderChip id={issue.id} view={view} />
              )}
            </li>
          ))}
        </ul>
      )}
      <div className="editor-actions">
        <button type="button" className="tbtn solid" disabled={!canSave} onClick={save}>
          {t("edit.save")}
        </button>
        <button type="button" className="tbtn ghost" onClick={onCancel}>
          {t("edit.cancel")}
        </button>
        <span className="hint">{t("edit.hint")}</span>
      </div>
    </div>
  );
}
