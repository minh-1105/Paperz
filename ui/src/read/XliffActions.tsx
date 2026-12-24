import { useState } from "react";
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import type { ImportXliff, XliffRejected } from "../api/generated";
import { Icon } from "../shell/icons";

/** What the XLIFF buttons of a paper call. */
export interface XliffApi {
  /** Asks where to save, then saves; `false` if the user cancelled. */
  save: (docId: string, title: string) => Promise<boolean>;
  /** Asks for a file to read; `null` if the user cancelled. */
  pick: () => Promise<string | null>;
  read: (docId: string, source: string, overwrite: string[]) => Promise<ImportXliff>;
}

type State =
  | { status: "idle" }
  | { status: "running" }
  | { status: "saved" }
  | { status: "read"; result: ImportXliff; source: string }
  | { status: "error"; code: string };

function problemText(r: XliffRejected, t: TFunction): string {
  const p = r.problem;
  switch (p.kind) {
    case "unreadable":
      return p.problem.kind === "unknown_code"
        ? t("sidebar.xliff.problem.unknownCode", { id: r.id, code: p.problem.code })
        : t("sidebar.xliff.problem.incomplete", { id: r.id });
    case "not_in_paper":
      return t("sidebar.xliff.problem.notInPaper", { id: r.id });
    default:
      return t(`sidebar.xliff.problem.${p.kind}`, { id: r.id });
  }
}

function errorText(code: string, t: TFunction): string {
  switch (code) {
    case "other_paper":
      return t("sidebar.xliff.error.otherPaper");
    case "not_xliff":
      return t("sidebar.xliff.error.notXliff");
    case "too_large":
      return t("sidebar.xliff.error.tooLarge");
    default:
      return t("sidebar.xliff.error.failed", { message: code });
  }
}

/** A paper's translations to and from an XLIFF file, for translation tools outside PaperZ. */
export function XliffActions({
  docId,
  title,
  api,
  onRead,
}: {
  docId: string;
  title: string;
  api: XliffApi;
  /** After a file was read that saved something. */
  onRead: () => void;
}) {
  const { t } = useTranslation();
  const [state, setState] = useState<State>({ status: "idle" });
  const fail = (e: unknown) => setState({ status: "error", code: String(e) });
  const save = () => {
    setState({ status: "running" });
    api.save(docId, title).then((done) => setState(done ? { status: "saved" } : { status: "idle" }), fail);
  };
  const read = (source: string, overwrite: string[]) => {
    setState({ status: "running" });
    api.read(docId, source, overwrite).then((result) => {
      setState({ status: "read", result, source });
      if (result.saved.length > 0) onRead();
    }, fail);
  };
  const pick = () => {
    api.pick().then((source) => {
      if (source) read(source, []);
    }, fail);
  };
  const running = state.status === "running";
  return (
    <div className="xliff-actions">
      <div className="confirm-actions">
        <button type="button" className="tbtn" disabled={running} onClick={save}>
          <Icon name="download" size={13} /> {t("sidebar.xliff.export")}
        </button>
        <button type="button" className="tbtn" disabled={running} onClick={pick}>
          <Icon name="upload" size={13} /> {t("sidebar.xliff.import")}
        </button>
      </div>
      {running && <p role="status">{t("sidebar.xliff.running")}</p>}
      {state.status === "saved" && <p role="status">{t("sidebar.xliff.saved")}</p>}
      {state.status === "error" && (
        <p className="error" role="alert">
          {errorText(state.code, t)}
        </p>
      )}
      {state.status === "read" && (
        <>
          <p role="status">
            {state.result.saved.length > 0
              ? t("sidebar.xliff.read", { count: state.result.saved.length })
              : t("sidebar.xliff.nothing")}
          </p>
          {state.result.conflicts.length > 0 && (
            <div role="alert">
              <p>
                {t("sidebar.xliff.conflicts", {
                  count: state.result.conflicts.length,
                  ids: state.result.conflicts.map((c) => c.id).join(", "),
                })}
              </p>
              <button
                type="button"
                className="tbtn"
                onClick={() => read(state.source, state.result.conflicts.map((c) => c.id))}
              >
                {t("sidebar.xliff.overwrite")}
              </button>
            </div>
          )}
          {state.result.rejected.length > 0 && (
            <div role="alert">
              <p>{t("sidebar.xliff.rejected")}</p>
              <ul className="xliff-rejected">
                {state.result.rejected.map((r) => (
                  <li key={r.id}>{problemText(r, t)}</li>
                ))}
              </ul>
            </div>
          )}
        </>
      )}
    </div>
  );
}
