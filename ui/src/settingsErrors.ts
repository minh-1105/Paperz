import type { TFunction } from "i18next";

/** A missing setting reported by a command that runs a model, which Settings can fix. */
export function needsSettings(error: string): boolean {
  return error.startsWith("model_not_set:") || error.startsWith("missing_key:");
}

/** The missing setting in `error` (`model_not_set:<mode>`, `missing_key:<provider>`), in the
 *  user's language; `null` for any other error. */
export function settingsMessage(error: string, t: TFunction): string | null {
  const [code, value = ""] = error.split(":", 2);
  if (code === "model_not_set") {
    return t("translate.modelNotSet", {
      mode: t(value === "careful" ? "translate.careful" : "translate.draft"),
      key: value,
    });
  }
  if (code === "missing_key") return t("translate.missingKey", { provider: value });
  return null;
}
