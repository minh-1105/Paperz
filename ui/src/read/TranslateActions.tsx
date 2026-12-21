import { useCallback, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Icon } from "../shell/icons";
import { useDismiss } from "../shell/useDismiss";

interface Props {
  onTranslate: () => void;
  /** Translate every unit again (the caller asks first about your own edits). */
  onRetranslate: () => void;
  onStop: () => void;
  /** A translation is running: the button stops it. */
  running: boolean;
  /** No section to translate. */
  disabled?: boolean;
}

/** The read mode's actions in the top bar: Translate this section (Stop while it runs), and
 *  a menu with Translate the whole section again. */
export function TranslateActions({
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
