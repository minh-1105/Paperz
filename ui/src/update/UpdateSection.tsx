import { useTranslation } from "react-i18next";
import { useAsync } from "../useAsync";
import type { UpdateApi, Updates } from "./useUpdate";

/** Settings: the version, a check now, and the daily check on or off. A release found shows
 *  in the bar at the top (`UpdateNotice`). */
export function UpdateSection({ updates, api }: { updates: Updates; api: UpdateApi }) {
  const { t } = useTranslation();
  const [version] = useAsync(api.version, "version");
  const { state } = updates;
  const found = "info" in state;
  return (
    <section>
      <h2 className="field-label">{t("update.section")}</h2>
      <p className="hint">{t("update.hint")}</p>
      <fieldset className="setting-row">
        <legend>
          {t("update.version", { version: version.status === "done" ? version.value : "…" })}
        </legend>
        <div className="setting-line">
          <button
            type="button"
            className="btn"
            disabled={state.status === "checking" || (found && state.status !== "available")}
            onClick={updates.check}
          >
            {t(state.status === "checking" ? "update.checking" : "update.check")}
          </button>
          <span className="setting-status" role="status">
            {state.status === "latest" && t("update.latest")}
            {found && t("update.available", { version: state.info.version })}
          </span>
        </div>
        {state.status === "checkFailed" && (
          <p className="setting-error" role="alert">
            {t("update.checkFailed", { message: state.message })}
          </p>
        )}
        <label className="check">
          <input
            type="checkbox"
            checked={updates.auto}
            onChange={(e) => updates.setAuto(e.target.checked)}
          />
          {t("update.auto")}
        </label>
      </fieldset>
    </section>
  );
}
