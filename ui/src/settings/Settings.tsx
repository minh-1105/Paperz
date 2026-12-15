import { useEffect, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import type { LlmSettings, TranslationMode } from "../api/generated";

/** What the screen reads and writes; the app passes the Tauri commands. */
export interface SettingsApi {
  load: () => Promise<LlmSettings>;
  setModel: (mode: TranslationMode, model: string) => Promise<void>;
  setOllamaUrl: (url: string) => Promise<void>;
  setKey: (provider: string, key: string) => Promise<void>;
  deleteKey: (provider: string) => Promise<void>;
}

const PROVIDERS = ["anthropic", "openai", "gemini", "ollama"] as const;
const PROVIDER_NAMES: Record<string, string> = {
  anthropic: "Anthropic",
  openai: "OpenAI",
  gemini: "Gemini",
  ollama: "Ollama",
};

/** The result of the last action on a row: saved, or the error to show under it. */
type RowState = { kind: "saved" } | { kind: "error"; message: string } | null;

/** Models for draft and careful translations, the Ollama address and API keys. Opens in the
 *  main area (no modal); Escape closes it (App). Keys go to the OS keychain and are never
 *  shown again: the screen only knows whether one is set. */
export function Settings({ api }: { api: SettingsApi }) {
  const { t } = useTranslation();
  const [settings, setSettings] = useState<LlmSettings | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);

  const reload = () =>
    api.load().then(
      (s) => {
        setSettings(s);
        setLoadError(null);
      },
      (e: unknown) => setLoadError(String(e)),
    );
  useEffect(() => {
    void reload();
    // Load once when the screen opens.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  return (
    <div className="panel settings">
      <h1>{t("settings.title")}</h1>
      {loadError && <p className="notice">{loadError}</p>}
      {settings && (
        <>
          <section>
            <h2 className="field-label">{t("settings.models")}</h2>
            <p className="hint">{t("settings.modelsHint")}</p>
            <ModelRow
              mode="draft"
              value={settings.draft ?? null}
              onSave={(model) => api.setModel("draft", model).then(reload)}
            />
            <ModelRow
              mode="careful"
              value={settings.careful ?? null}
              onSave={(model) => api.setModel("careful", model).then(reload)}
            />
          </section>
          <section>
            <h2 className="field-label">{t("settings.keys")}</h2>
            <p className="hint">{t("settings.keysHint")}</p>
            {settings.keys.map((k) => (
              <KeyRow
                key={k.provider}
                provider={k.provider}
                set={k.set}
                onSave={(key) => api.setKey(k.provider, key).then(reload)}
                onDelete={() => api.deleteKey(k.provider).then(reload)}
              />
            ))}
          </section>
          <section>
            <OllamaRow
              value={settings.ollama_url}
              onSave={(url) => api.setOllamaUrl(url).then(reload)}
            />
          </section>
        </>
      )}
    </div>
  );
}

/** Runs a row's action and keeps its outcome for the line under the row. */
function useRowAction(): [RowState, boolean, (action: () => Promise<unknown>) => void] {
  const [state, setState] = useState<RowState>(null);
  const [busy, setBusy] = useState(false);
  const run = (action: () => Promise<unknown>) => {
    setBusy(true);
    setState(null);
    action().then(
      () => {
        setBusy(false);
        setState({ kind: "saved" });
      },
      (e: unknown) => {
        setBusy(false);
        setState({ kind: "error", message: String(e) });
      },
    );
  };
  return [state, busy, run];
}

function Row({
  legend,
  status,
  state,
  children,
}: {
  legend: string;
  status?: ReactNode;
  state: RowState;
  children: ReactNode;
}) {
  const { t } = useTranslation();
  return (
    <fieldset className="setting-row">
      <legend>{legend}</legend>
      <div className="setting-line">
        {children}
        {state?.kind === "saved" ? <span className="setting-status">{t("settings.saved")}</span> : status}
      </div>
      {state?.kind === "error" && (
        <p className="setting-error" role="alert">
          {state.message}
        </p>
      )}
    </fieldset>
  );
}

function ModelRow({
  mode,
  value,
  onSave,
}: {
  mode: TranslationMode;
  value: string | null;
  onSave: (model: string) => Promise<unknown>;
}) {
  const { t } = useTranslation();
  const [current, name] = value ? splitModel(value) : ["openai", ""];
  const [provider, setProvider] = useState(current);
  const [model, setModel] = useState(name);
  const [state, busy, run] = useRowAction();
  const label = t(mode === "careful" ? "translate.careful" : "translate.draft");
  return (
    <Row
      legend={label}
      state={state}
      status={value === null && <span className="setting-status">{t("settings.noModel")}</span>}
    >
      <select
        className="tsel"
        aria-label={t("settings.provider", { mode: label })}
        value={provider}
        onChange={(e) => setProvider(e.target.value)}
      >
        {PROVIDERS.map((p) => (
          <option key={p} value={p}>
            {PROVIDER_NAMES[p]}
          </option>
        ))}
      </select>
      <input
        className="input"
        aria-label={t("settings.modelName", { mode: label })}
        placeholder={t("settings.modelPlaceholder")}
        value={model}
        onChange={(e) => setModel(e.target.value)}
      />
      <button
        type="button"
        className="btn solid"
        disabled={busy || model.trim() === ""}
        onClick={() => run(() => onSave(`${provider}::${model.trim()}`))}
      >
        {t("settings.save")}
      </button>
    </Row>
  );
}

function splitModel(value: string): [string, string] {
  const at = value.indexOf("::");
  return at < 0 ? ["openai", value] : [value.slice(0, at), value.slice(at + 2)];
}

function KeyRow({
  provider,
  set,
  onSave,
  onDelete,
}: {
  provider: string;
  set: boolean;
  onSave: (key: string) => Promise<unknown>;
  onDelete: () => Promise<unknown>;
}) {
  const { t } = useTranslation();
  const [key, setKey] = useState("");
  const [state, busy, run] = useRowAction();
  const name = PROVIDER_NAMES[provider] ?? provider;
  return (
    <Row
      legend={name}
      state={state?.kind === "error" ? state : null}
      status={
        <span className="setting-status">
          <span className={set ? "key-mark on" : "key-mark"} aria-hidden />
          {t(set ? "settings.keySet" : "settings.keyMissing")}
        </span>
      }
    >
      <input
        className="input"
        type="password"
        autoComplete="off"
        spellCheck={false}
        aria-label={t("settings.keyFor", { provider: name })}
        placeholder={t(set ? "settings.keyReplace" : "settings.keyPlaceholder")}
        value={key}
        onChange={(e) => setKey(e.target.value)}
      />
      <button
        type="button"
        className="btn solid"
        disabled={busy || key.trim() === ""}
        onClick={() =>
          run(() =>
            onSave(key).then(() => {
              setKey("");
            }),
          )
        }
      >
        {t("settings.save")}
      </button>
      {set && (
        <button type="button" className="btn" disabled={busy} onClick={() => run(onDelete)}>
          {t("settings.delete")}
        </button>
      )}
    </Row>
  );
}

function OllamaRow({ value, onSave }: { value: string; onSave: (url: string) => Promise<unknown> }) {
  const { t } = useTranslation();
  const [url, setUrl] = useState(value);
  const [state, busy, run] = useRowAction();
  return (
    <Row legend="Ollama" state={state}>
      <input
        className="input"
        aria-label={t("settings.ollamaUrl")}
        value={url}
        onChange={(e) => setUrl(e.target.value)}
      />
      <button
        type="button"
        className="btn solid"
        disabled={busy || url.trim() === ""}
        onClick={() => run(() => onSave(url.trim()))}
      >
        {t("settings.save")}
      </button>
    </Row>
  );
}
