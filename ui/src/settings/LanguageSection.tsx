import { useTranslation } from "react-i18next";
import { LANGUAGES, setLanguage, type Language } from "../i18n";

/** Settings: the language of the app itself. Applies at once and is remembered. */
export function LanguageSection() {
  const { t, i18n } = useTranslation();
  return (
    <section>
      <h2 className="field-label">{t("settings.language")}</h2>
      <p className="hint">{t("settings.languageHint")}</p>
      <div className="setting-row">
        <div className="setting-line">
          <select
            className="tsel"
            aria-label={t("settings.language")}
            value={i18n.language}
            onChange={(e) => setLanguage(e.target.value as Language)}
          >
            {LANGUAGES.map((language) => (
              <option key={language} value={language} lang={language}>
                {t(`settings.languages.${language}`)}
              </option>
            ))}
          </select>
        </div>
      </div>
    </section>
  );
}
