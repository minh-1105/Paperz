import { useCallback, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Icon } from "../shell/icons";
import { useDismiss } from "../shell/useDismiss";

interface Props {
  onTranslate: () => void;
  /** Translate every unit of the section again (the caller asks first about your own edits).
   *  Without it there is no menu. */
  onRetranslate?: () => void;
  onStop: () => void;
  /** A translation is running: the button stops it. */
  running: boolean;
  /** Nothing to translate. */
  disabled?: boolean;
  /** `paper` where no section is on screen: the button then covers the whole paper. */
  scope?: "section" | "paper";
  /** What the button does, or why it cannot. */
  hint?: string;
}

/** The read mode's actions in the top bar: Translate this section, or the paper (Stop while
 *  it runs), and for a section a menu with Translate the whole section again. */
export function TranslateActions({
  onTranslate,
  onRetranslate,
  onStop,
  running,
  disabled = false,
  scope = "section",
  hint,
}: Props) {
  const { t } = useTranslation();
  const [menuOpen, setMenuOpen] = useState(false);
  const wrap = useRef<HTMLDivElement>(null);
  const closeMenu = useCallback(() => setMenuOpen(false), []);
  return (
    <div className="translate-actions">
      <div className={onRetranslate ? "split-btn menu-wrap" : "menu-wrap"} ref={wrap}>
        {running ? (
          <button type="button" className="tbtn" onClick={onStop}>
            <span className="stop-mark" aria-hidden />
            {t("translate.stop")}
          </button>
        ) : (
          <button
            type="button"
            className="tbtn solid"
            title={hint}
            disabled={disabled}
            onClick={onTranslate}
          >
            {t(scope === "paper" ? "translate.runPaper" : "translate.run")}
          </button>
        )}
        {onRetranslate && (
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
        )}
        {menuOpen && onRetranslate && (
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
