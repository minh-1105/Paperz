import { useTranslation } from "react-i18next";
import { Spinner } from "../components/ui/spinner-clean";
import { Meter } from "../shell/ProgressMark";
import type { Updates } from "./useUpdate";

/** The bar under the top bar when a newer release exists: what is new, the download, and
 *  the restart. Nothing otherwise. */
export function UpdateNotice({ updates }: { updates: Updates }) {
  const { t } = useTranslation();
  const { state } = updates;
  if (!("info" in state)) return null;
  const waiting = state.status === "available" || state.status === "ready";
  if (updates.hidden && waiting) return null;
  const { version, notes } = state.info;
  const error = "error" in state ? state.error : undefined;
  return (
    <section className="update-bar" aria-label={t("update.title")}>
      <div className="update-line">
        <strong role="status">{t(`update.${state.status}`, { version })}</strong>
        {state.status === "installing" && <Spinner size={12} />}
        {state.status === "downloading" && <Download {...state.progress} />}
        <span className="grow" />
        {state.status === "available" && (
          <button type="button" className="btn solid" onClick={updates.update}>
            {t("update.update")}
          </button>
        )}
        {state.status === "ready" && (
          <button type="button" className="btn solid" onClick={updates.install}>
            {t("update.restart")}
          </button>
        )}
        {waiting && (
          <button type="button" className="btn" onClick={updates.later}>
            {t("update.later")}
          </button>
        )}
      </div>
      {state.status === "ready" && !error && <p className="hint">{t("update.busy")}</p>}
      {error && (
        <p className="error" role="alert">
          {error === "not_saved" ? t("update.notSaved") : t("update.failed", { message: error })}
        </p>
      )}
      {state.status === "available" && notes && (
        <details>
          <summary>{t("update.notes")}</summary>
          <p className="update-notes">{notes}</p>
        </details>
      )}
    </section>
  );
}

function Download({ done, total }: { done: number; total?: number | null }) {
  const { t } = useTranslation();
  const mb = (bytes: number) => (bytes / 1_000_000).toFixed(0);
  return (
    <>
      {total ? <Meter done={done} total={total} /> : <Spinner size={12} />}
      <span className="pane-note">
        {total ? t("update.size", { done: mb(done), total: mb(total) }) : `${mb(done)} MB`}
      </span>
    </>
  );
}
