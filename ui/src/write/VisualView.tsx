import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { Formula } from "../richText";
import { visualBlocks, type Inline, type VisualBlock } from "./visual";

interface Props {
  /** The file's text, unsaved edits included. */
  text: string;
  /** The file's name, for screen readers. */
  label: string;
  /** A block was clicked: show its line in the code. */
  onLine: (line: number) => void;
}

/** "Trực quan": the open .tex file read block by block, read-only. Clicking a block goes to
 *  its line in the code. */
export function VisualView({ text, label, onLine }: Props) {
  const { t } = useTranslation();
  const blocks = useMemo(() => visualBlocks(text), [text]);
  return (
    <article className="visual" aria-label={t("write.visualOf", { name: label })}>
      {blocks.length === 0 && <p className="muted center">{t("write.visualEmpty")}</p>}
      {blocks.map((b, i) => (
        <div
          key={i}
          className={`visual-block ${b.kind}`}
          role="button"
          tabIndex={0}
          title={t("write.toLine", { line: b.line })}
          onClick={() => onLine(b.line)}
          onKeyDown={(e) => {
            if (e.key === "Enter") onLine(b.line);
          }}
        >
          <Block block={b} />
        </div>
      ))}
    </article>
  );
}

function Block({ block }: { block: VisualBlock }) {
  switch (block.kind) {
    case "title":
      return (
        <h1>
          <Inlines parts={block.text} />
        </h1>
      );
    case "heading": {
      const Tag = (["h2", "h3", "h4", "h5"] as const)[block.level - 1] ?? "h5";
      return (
        <Tag>
          <Inlines parts={block.text} />
        </Tag>
      );
    }
    case "paragraph":
      return (
        <p>
          <Inlines parts={block.text} />
        </p>
      );
    case "math":
      return <Formula latex={block.latex} display />;
    case "code":
      return <pre>{block.text}</pre>;
    case "command":
      return <code className="visual-command">{block.text}</code>;
  }
}

function Inlines({ parts }: { parts: Inline[] }) {
  return (
    <>
      {parts.map((p, i) => {
        if (p.kind === "math") return <Formula key={i} latex={p.latex} />;
        if (p.kind === "command") {
          return (
            <code key={i} className="visual-command">
              {p.text}
            </code>
          );
        }
        if (p.style === "bold") return <strong key={i}>{p.text}</strong>;
        if (p.style === "italic") return <em key={i}>{p.text}</em>;
        if (p.style === "code") return <code key={i}>{p.text}</code>;
        return <span key={i}>{p.text}</span>;
      })}
    </>
  );
}
