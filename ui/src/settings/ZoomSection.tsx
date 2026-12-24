import { useTranslation } from "react-i18next";
import { ZOOM_STEPS, useUiZoom } from "../shell/uiZoom";

/** Settings: the size of the whole interface (the same as Ctrl + = / − / 0). */
export function ZoomSection() {
  const { t } = useTranslation();
  const { zoom, set } = useUiZoom();
  return (
    <section>
      <h2 className="field-label">{t("settings.zoom")}</h2>
      <p className="hint">{t("settings.zoomHint")}</p>
      <div className="setting-row">
        <div className="setting-line">
          <select
            className="tsel"
            aria-label={t("settings.zoom")}
            value={String(zoom)}
            onChange={(e) => set(Number(e.target.value))}
          >
            {ZOOM_STEPS.map((step) => (
              <option key={step} value={String(step)}>
                {Math.round(step * 100)}%
              </option>
            ))}
          </select>
        </div>
      </div>
    </section>
  );
}
