import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import type { AgentConnection } from "../api/generated";

/** How to let Claude Desktop or Claude Code translate in this library with the user's own
 *  Claude plan, through `mcp-server` (no API key in PaperZ). Shows what to paste, with a
 *  copy button each. */
export function AgentSection({ load }: { load: () => Promise<AgentConnection> }) {
  const { t } = useTranslation();
  const [connection, setConnection] = useState<AgentConnection | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    load().then(setConnection, (e: unknown) => setError(String(e)));
    // Load once when Settings opens.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  return (
    <section>
      <h2 className="field-label">{t("agent.title")}</h2>
      <p className="hint">{t("agent.hint")}</p>
      {error && (
        <p className="setting-error" role="alert">
          {error}
        </p>
      )}
      {connection && !connection.mcp_server && <p className="tex-missing">{t("agent.missing")}</p>}
      {connection?.desktop_config && (
        <Snippet legend={t("agent.desktop")} hint={t("agent.desktopHint")} text={connection.desktop_config} />
      )}
      {connection?.code_command && (
        <Snippet legend={t("agent.code")} hint={t("agent.codeHint")} text={connection.code_command} />
      )}
      {connection?.mcp_server && <p className="hint">{t("agent.then")}</p>}
    </section>
  );
}

function Snippet({ legend, hint, text }: { legend: string; hint: string; text: string }) {
  const { t } = useTranslation();
  const [copied, setCopied] = useState<"no" | "yes" | "failed">("no");
  return (
    <fieldset className="setting-row">
      <legend>{legend}</legend>
      <p className="hint">{hint}</p>
      <pre className="snippet">{text}</pre>
      <div className="setting-line">
        <button
          type="button"
          className="btn"
          onClick={() =>
            navigator.clipboard.writeText(text).then(
              () => setCopied("yes"),
              () => setCopied("failed"),
            )
          }
        >
          {t("agent.copy")}
        </button>
        {copied !== "no" && (
          <span className="setting-status" role="status">
            {t(copied === "yes" ? "agent.copied" : "agent.copyFailed")}
          </span>
        )}
      </div>
    </fieldset>
  );
}
