import type { TFunction } from "i18next";

/** The text of each code a command that runs a model may reject with. */
const MESSAGES: Record<string, string> = {
  model_not_set: "translate.modelNotSet",
  missing_key: "translate.missingKey",
  bad_key: "translate.badKey",
  unknown_model: "translate.unknownModel",
  rate_limited: "translate.rateLimited",
  daily_limit: "translate.dailyLimit",
  overloaded: "translate.overloaded",
  no_answer: "translate.noAnswer",
  unreachable: "translate.unreachable",
};

function parts(error: string): [string, string, string] {
  // A model's name may hold colons itself (`qwen3:8b`).
  const [code = "", provider = "", ...model] = error.split(":");
  return [code, provider, model.join(":")];
}

/** Whether Settings is the place to fix `error`: a missing key, another model… */
export function needsSettings(error: string): boolean {
  return Object.hasOwn(MESSAGES, parts(error)[0]);
}

/** `error` in the user's language if it is one of the codes (`<code>:<provider>[:<model>]`,
 *  `model_not_set:<mode>`); `null` for any other error. */
export function settingsMessage(error: string, t: TFunction): string | null {
  const [code, provider, model] = parts(error);
  const key = Object.hasOwn(MESSAGES, code) ? MESSAGES[code] : undefined;
  return key ? t(key, { provider, model }) : null;
}
