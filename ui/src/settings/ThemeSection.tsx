import { useTranslation } from "react-i18next";
import { THEMES, type Theme, useTheme } from "../shell/theme";

/** Settings: the app's colours. PDF pages stay white in every theme. */
export function ThemeSection() {
  const { t } = useTranslation();
  const { theme, set } = useTheme();
  return (
    <section>
      <h2 className="field-label">{t("settings.theme")}</h2>
      <p className="hint">{t("settings.themeHint")}</p>
      <div className="setting-row">
        <div className="setting-line">
          <select
            className="tsel"
            aria-label={t("settings.theme")}
            value={theme}
            onChange={(e) => set(e.target.value as Theme)}
          >
            {THEMES.map((name) => (
              <option key={name} value={name}>
                {t(`settings.themes.${name}`)}
              </option>
            ))}
          </select>
        </div>
      </div>
    </section>
  );
}
