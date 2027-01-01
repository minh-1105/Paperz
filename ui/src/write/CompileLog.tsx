import { useTranslation } from "react-i18next";
import { cleanLogPath } from "./compileMarks";
import type { LogMessage, ProjectCompile, Severity } from "../api/generated";

const ORDER: Record<Severity, number> = { error: 0, warning: 1, info: 2 };

/** Errors first, then warnings, then the rest, each kept in log order. */
export function sortMessages(messages: LogMessage[]): LogMessage[] {
  return messages
    .map((m, i) => ({ m, i }))
    .sort((a, b) => ORDER[a.m.severity] - ORDER[b.m.severity] || a.i - b.i)
    .map(({ m }) => m);
}

interface Props {
  result: ProjectCompile;
  /** Opens a project file at a line. */
  onOpen: (file: string, line: number) => void;
}

/** The last compile's messages; one with a file and line opens it. The raw log is below. */
export function CompileLog({ result, onOpen }: Props) {
  const { t } = useTranslation();
  const messages = sortMessages(result.messages);
  const count = (s: Severity) => result.messages.filter((m) => m.severity === s).length;
  return (
    <section className="compile-log" aria-label={t("compile.log")}>
      <p className="compile-counts">
        {t("compile.counts", { errors: count("error"), warnings: count("warning") })}
      </p>
      {messages.length > 0 && (
        <ul className="log-list">
          {messages.map((m, i) => {
            const place = m.file ? (m.line ? `${m.file}:${m.line}` : m.file) : null;
            const body = (
              <>
                <span className={`sev sev-${m.severity}`} aria-hidden />
                <span className="sr">{t(`compile.severity.${m.severity}`)}</span>
                {place && <span className="log-place">{place}</span>}
                <span className="log-text">{m.message}</span>
              </>
            );
            const { file, line } = m;
            return (
              <li key={i}>
                {file ? (
                  <button type="button" className="log-item" onClick={() => onOpen(cleanLogPath(file), line ?? 1)}>
                    {body}
                  </button>
                ) : (
                  <div className="log-item">{body}</div>
                )}
              </li>
            );
          })}
        </ul>
      )}
      <details className="raw-log">
        <summary>{t("compile.rawLog")}</summary>
        <pre>{result.log}</pre>
      </details>
    </section>
  );
}
