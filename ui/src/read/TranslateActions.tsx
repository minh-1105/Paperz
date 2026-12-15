import { useCallback, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type { TranslationMode } from "../api/generated";
import { Icon } from "../shell/icons";
import { useDismiss } from "../shell/useDismiss";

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
  /** Translate every unit again (the caller asks first about your own edits). */
  onRetranslate: () => void;
  onStop: () => void;
  /** A translation is running: the button stops it. */
  running: boolean;
  /** No section to translate. */
  disabled?: boolean;
}

/** The read mode's actions in the top bar: draft or careful, Translate this section (Stop
 *  while it runs), and a menu with Translate the whole section again. */
export function TranslateActions({
  mode,
  onMode,
  onTranslate,
  onRetranslate,
  onStop,
  running,
  disabled = false,
}: Props) {
  const { t } = useTranslation();
  const [menuOpen, setMenuOpen] = useState(false);
  const wrap = useRef<HTMLDivElement>(null);
  const closeMenu = useCallback(() => setMenuOpen(false), []);
  return (
    <div className="translate-actions">
      <select
        className="tsel"
        aria-label={t("translate.mode")}
        title={t(mode === "careful" ? "translate.carefulHint" : "translate.draftHint")}
        value={mode}
        disabled={running}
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
      <div className="split-btn menu-wrap" ref={wrap}>
        {running ? (
          <button type="button" className="tbtn" onClick={onStop}>
            <span className="stop-mark" aria-hidden />
            {t("translate.stop")}
          </button>
        ) : (
          <button type="button" className="tbtn solid" disabled={disabled} onClick={onTranslate}>
            {t("translate.run")}
          </button>
        )}
        <button
          type="button"
          className={running ? "tbtn more" : "tbtn solid more"}
          aria-label={t("translate.more")}
          title={t("translate.more")}
          aria-haspopup="menu"
          aria-expanded={menuOpen}
          disabled={running || disabled}
          onClick={() => setMenuOpen((open) => !open)}
        >
          <Icon name="chevron" size={12} />
        </button>
        {menuOpen && (
          <TranslateMenu
            area={wrap}
            onClose={closeMenu}
            onRetranslate={() => {
              closeMenu();
              onRetranslate();
            }}
          />
        )}
      </div>
    </div>
  );
}

function TranslateMenu({
  area,
  onClose,
  onRetranslate,
}: {
  area: React.RefObject<HTMLDivElement | null>;
  onClose: () => void;
  onRetranslate: () => void;
}) {
  const { t } = useTranslation();
  useDismiss(area, onClose);
  return (
    <div className="menu" role="menu">
      <button type="button" role="menuitem" onClick={onRetranslate}>
        {t("translate.again")}
      </button>
      <div className="menu-cap">{t("translate.againHint")}</div>
    </div>
  );
}
