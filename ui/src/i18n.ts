import i18n from "i18next";
import { initReactI18next } from "react-i18next";
import en from "./locales/en.json";
import vi from "./locales/vi.json";

export const resources = { vi: { translation: vi }, en: { translation: en } } as const;

export type Language = keyof typeof resources;
export const LANGUAGES: readonly Language[] = ["vi", "en"];
const LANGUAGE_KEY = "paperz.language";

/** The language the user chose; Vietnamese if none (or an unknown value) is stored. */
export function savedLanguage(): Language {
  try {
    const saved = localStorage.getItem(LANGUAGE_KEY);
    return LANGUAGES.find((language) => language === saved) ?? "vi";
  } catch {
    return "vi";
  }
}

/** Shows the app in `language` from now on. */
export function setLanguage(language: Language): void {
  try {
    localStorage.setItem(LANGUAGE_KEY, language);
  } catch {
    // Not remembered; the choice still applies now.
  }
  void i18n.changeLanguage(language);
}

// Screen readers pick their voice from this.
i18n.on("languageChanged", (language) => {
  document.documentElement.lang = language;
});

void i18n.use(initReactI18next).init({
  resources,
  lng: savedLanguage(),
  fallbackLng: "vi",
  interpolation: { escapeValue: false },
});

export default i18n;
