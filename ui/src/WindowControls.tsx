import { getCurrentWindow } from "@tauri-apps/api/window";
import { useTranslation } from "react-i18next";

export interface WindowActions {
  close: () => void;
  minimize: () => void;
  toggleMaximize: () => void;
}

/** The app window, which has no title bar of its own (tauri.conf.json: decorations off). */
export function appWindow(): WindowActions {
  return {
    close: () => void getCurrentWindow().close(),
    minimize: () => void getCurrentWindow().minimize(),
    toggleMaximize: () => void getCurrentWindow().toggleMaximize(),
  };
}

/** Close, minimize and zoom as round buttons, in macOS order; black and white, so the
 *  symbols show on hover instead of colours. */
export function WindowControls({ actions }: { actions: WindowActions }) {
  const { t } = useTranslation();
  return (
    <div className="window-controls">
      <button type="button" className="light" aria-label={t("window.close")} onClick={actions.close}>
        <span aria-hidden>×</span>
      </button>
      <button type="button" className="light" aria-label={t("window.minimize")} onClick={actions.minimize}>
        <span aria-hidden>−</span>
      </button>
      <button
        type="button"
        className="light"
        aria-label={t("window.maximize")}
        onClick={actions.toggleMaximize}
      >
        <span aria-hidden>+</span>
      </button>
    </div>
  );
}
