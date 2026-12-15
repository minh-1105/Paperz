import { useTranslation } from "react-i18next";
import type { TranslationMode } from "../api/generated";

const MODE_KEY = "paperz.translateMode";

/** The translation mode the user chose last; draft if none (or an unknown value) is stored. */
export function savedMode(): TranslationMode {
  try {
    return localStorage.getItem(MODE_KEY) === "careful" ? "careful" : "draft";
  } catch {
    return "draft";
  }
}

interface Props {
  mode: TranslationMode;
  onMode: (mode: TranslationMode) => void;
  onTranslate: () => void;
  /** A translation is running. */
  busy: boolean;
  /** No section to translate. */
  disabled?: boolean;
}

/** The read mode's actions in the top bar: draft or careful, and Translate this section. */
export function TranslateActions({ mode, onMode, onTranslate, busy, disabled = false }: Props) {
  const { t } = useTranslation();
  return (
    <div className="translate-actions">
      <select
        className="tsel"
        aria-label={t("translate.mode")}
        title={t(mode === "careful" ? "translate.carefulHint" : "translate.draftHint")}
        value={mode}
        onChange={(e) => {
          const next: TranslationMode = e.target.value === "careful" ? "careful" : "draft";
          try {
            localStorage.setItem(MODE_KEY, next);
          } catch {
            // Not remembered; the choice still applies now.
          }
          onMode(next);
        }}
      >
        <option value="draft">{t("translate.draft")}</option>
        <option value="careful">{t("translate.careful")}</option>
      </select>
      <button
        type="button"
        className="tbtn solid"
        disabled={busy || disabled}
        onClick={onTranslate}
      >
        {t("translate.run")}
      </button>
    </div>
  );
}
