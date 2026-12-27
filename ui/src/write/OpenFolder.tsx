import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { FolderChoice, FolderScan } from "../api/generated";
import { Icon } from "../shell/icons";
import { texErrorText } from "./NewProject";

interface Props {
  scan: FolderScan;
  /** Opens the chosen files; rejects with an error code. */
  onOpen: (choice: FolderChoice) => Promise<void>;
  onCancel: () => void;
}

/** The confirm step for a folder with several `.tex` files: which one is the original and
 *  which the translation. Opens in the main area (no modal); Escape closes it (App). */
export function OpenFolder({ scan, onOpen, onCancel }: Props) {
  const { t } = useTranslation();
  const guess = (index: number | null | undefined) =>
    index == null ? "" : (scan.candidates[index]?.path ?? "");
  const [original, setOriginal] = useState(() => guess(scan.original));
  const [translation, setTranslation] = useState(() => guess(scan.translation));
  const [useExisting, setUseExisting] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const hasPdf = scan.candidates.some(
    (c) => c.has_pdf && (c.path === original || c.path === translation),
  );
  const ready = original !== "" && translation !== "" && original !== translation;

  const open = () => {
    if (busy || !ready) return;
    setBusy(true);
    setError(null);
    onOpen({ translation, original, use_existing_pdf: hasPdf && useExisting }).then(
      () => setBusy(false),
      (e: unknown) => {
        setBusy(false);
        setError(texErrorText(t, String(e)));
      },
    );
  };

  const picker = (id: string, label: string, value: string, set: (path: string) => void) => (
    <section>
      <label className="field-label" htmlFor={id}>
        {label}
      </label>
      <select
        id={id}
        className="tsel folder-pick"
        value={value}
        disabled={busy}
        onChange={(e) => set(e.target.value)}
      >
        <option value="">{t("openFolder.choose")}</option>
        {scan.candidates.map((c) => (
          <option key={c.path} value={c.path}>
            {c.has_pdf ? t("openFolder.hasPdf", { path: c.path }) : c.path}
          </option>
        ))}
      </select>
    </section>
  );

  return (
    <div className="panel">
      <h1>{t("openFolder.title")}</h1>
      <p className="hint folder-path">{scan.folder}</p>
      {picker("folder-original", t("openFolder.original"), original, setOriginal)}
      {picker("folder-translation", t("openFolder.translation"), translation, setTranslation)}
      <section>
        <button
          type="button"
          className="tbtn"
          disabled={busy}
          onClick={() => {
            setOriginal(translation);
            setTranslation(original);
          }}
        >
          <Icon name="swap" size={14} />
          {t("openFolder.swap")}
        </button>
      </section>
      {hasPdf && (
        <section>
          <label className="check">
            <input
              type="checkbox"
              checked={useExisting}
              disabled={busy}
              onChange={(e) => setUseExisting(e.target.checked)}
            />
            {t("openFolder.useExisting")}
          </label>
        </section>
      )}
      <div className="confirm-actions">
        <button type="button" className="btn solid" disabled={busy || !ready} onClick={open}>
          {t("openFolder.open")}
        </button>
        <button type="button" className="btn ghost" onClick={onCancel}>
          {t("files.cancel")}
        </button>
      </div>
      {error && (
        <p className="error" role="alert">
          {error}
        </p>
      )}
    </div>
  );
}
