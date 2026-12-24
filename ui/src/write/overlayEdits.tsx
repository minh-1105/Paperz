import { useState, type ReactNode } from "react";
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import type { EditRejected, ReadEdits } from "../api/generated";
import type { ToolButton } from "./PdfToolbar";

type State =
  | { status: "idle" }
  | { status: "running" }
  | { status: "done"; result: ReadEdits }
  | { status: "error"; code: string };

/** The words of one edit that could not be saved. */
function problemText(r: EditRejected, t: TFunction): string {
  const at = { id: r.id, line: r.line };
  const p = r.problem;
  switch (p.kind) {
    case "missing":
      return t("overlayEdits.problem.missing", { id: p.piece });
    case "unreadable":
      return p.problem.kind === "braces"
        ? t("overlayEdits.problem.braces", at)
        : t(`overlayEdits.problem.${p.problem.kind}`, { ...at, found: p.problem.found });
    default:
      return t(`overlayEdits.problem.${p.kind}`, at);
  }
}

function errorText(code: string, t: TFunction): string {
  const colon = code.indexOf(":");
  const kind = colon < 0 ? code : code.slice(0, colon);
  const id = colon < 0 ? "" : code.slice(colon + 1);
  if (code === "not_saved") return t("overlayEdits.error.notSaved");
  if (code === "not_overlay") return t("overlayEdits.error.notOverlay");
  if (kind === "main_twice") return t("overlayEdits.error.twice", { id });
  if (kind === "main_unclosed") return t("overlayEdits.error.unclosed", { id });
  return t("overlayEdits.error.failed", { message: code });
}

/** Saving what the user changed in the `main.tex` of a project in a paper's own layout as the
 *  paper's translations: the toolbar button, and what it did, for under the toolbar. */
export function useOverlayEdits(
  read: ((overwrite: string[]) => Promise<ReadEdits>) | undefined,
  onOpenAt: (file: string, line: number) => void,
): { button: ToolButton | null; below: ReactNode } {
  const { t } = useTranslation();
  const [state, setState] = useState<State>({ status: "idle" });
  if (!read) return { button: null, below: null };
  const run = (overwrite: string[]) => {
    setState({ status: "running" });
    read(overwrite).then(
      (result) => setState({ status: "done", result }),
      (e: unknown) => setState({ status: "error", code: String(e) }),
    );
  };
  const button: ToolButton = {
    id: "readEdits",
    icon: "upload",
    label: t("overlayEdits.button"),
    onClick: () => run([]),
    disabled: state.status === "running",
    fold: 3,
  };
  let below: ReactNode = null;
  if (state.status === "running") {
    below = (
      <p className="compile-status" role="status">
        {t("overlayEdits.running")}
      </p>
    );
  } else if (state.status === "error") {
    below = (
      <p className="notice" role="alert">
        {errorText(state.code, t)}
      </p>
    );
  } else if (state.status === "done") {
    const { saved, conflicts, rejected } = state.result;
    below = (
      <div className="overlay-edits">
        <p className="compile-status" role="status">
          {saved.length > 0 ? t("overlayEdits.saved", { count: saved.length }) : t("overlayEdits.nothing")}
        </p>
        {conflicts.length > 0 && (
          <div className="notice" role="alert">
            <p>{t("overlayEdits.conflicts", { count: conflicts.length, ids: conflicts.map((c) => c.id).join(", ") })}</p>
            <button type="button" className="tbtn" onClick={() => run(conflicts.map((c) => c.id))}>
              {t("overlayEdits.overwrite")}
            </button>
          </div>
        )}
        {rejected.length > 0 && (
          <div className="notice" role="alert">
            <p>{t("overlayEdits.rejected")}</p>
            <ul>
              {rejected.map((r) => (
                <li key={r.id}>
                  <button
                    type="button"
                    className="log-item"
                    disabled={r.line === 0}
                    onClick={() => onOpenAt("main.tex", r.line)}
                  >
                    {problemText(r, t)}
                  </button>
                </li>
              ))}
            </ul>
          </div>
        )}
      </div>
    );
  }
  return { button, below };
}
