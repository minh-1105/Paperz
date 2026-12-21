import { useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";

/** The result of the last action on a row: saved, a note of its own, or the error to show
 *  under it. */
export type RowState =
  | { kind: "saved" }
  | { kind: "note"; message: string }
  | { kind: "error"; message: string } | null;

/** Runs a row's action and keeps its outcome for the line under the row. */
export function useRowAction(): [RowState, boolean, (action: () => Promise<unknown>) => void] {
  const [state, setState] = useState<RowState>(null);
  const [busy, setBusy] = useState(false);
  const run = (action: () => Promise<unknown>) => {
    setBusy(true);
    setState(null);
    action().then(
      () => {
        setBusy(false);
        setState({ kind: "saved" });
      },
      (e: unknown) => {
        setBusy(false);
        setState({ kind: "error", message: String(e) });
      },
    );
  };
  return [state, busy, run];
}

export function Row({
  legend,
  status,
  state,
  children,
}: {
  legend: string;
  status?: ReactNode;
  state: RowState;
  children: ReactNode;
}) {
  const { t } = useTranslation();
  return (
    <fieldset className="setting-row">
      <legend>{legend}</legend>
      <div className="setting-line">
        {children}
        {state?.kind === "saved" ? (
          <span className="setting-status">{t("settings.saved")}</span>
        ) : state?.kind === "note" ? (
          <span className="setting-status" role="status">
            {state.message}
          </span>
        ) : (
          status
        )}
      </div>
      {state?.kind === "error" && (
        <p className="setting-error" role="alert">
          {state.message}
        </p>
      )}
    </fieldset>
  );
}
