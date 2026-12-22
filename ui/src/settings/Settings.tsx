import { useEffect, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import type { AgentConnection, LlmSettings, TexSettings, TranslationMode } from "../api/generated";
import { AgentSection } from "./AgentSection";
import { settingsMessage } from "../settingsErrors";
import { Row, useRowAction, type RowState } from "./Row";
import { TexSection } from "./TexSection";

/** What the screen reads and writes; the app passes the Tauri commands. */
export interface SettingsApi {
  load: () => Promise<LlmSettings>;
  setModel: (mode: TranslationMode, model: string) => Promise<void>;
  /** `null`: the translation model reviews. */
  setReviewModel: (model: string | null) => Promise<void>;
  listModels: (provider: string) => Promise<string[]>;
  checkModel: (model: string) => Promise<void>;
  setOllamaUrl: (url: string) => Promise<void>;
  setKey: (provider: string, key: string) => Promise<void>;
  deleteKey: (provider: string) => Promise<void>;
  loadTex: () => Promise<TexSettings>;
  rediscoverTex: () => Promise<TexSettings>;
  setCompileTimeout: (secs: number) => Promise<void>;
  agentConnection: () => Promise<AgentConnection>;
}

const PROVIDERS = ["anthropic", "openai", "gemini", "ollama"] as const;
const PROVIDER_NAMES: Record<string, string> = {
  anthropic: "Anthropic",
  openai: "OpenAI",
  gemini: "Gemini",
  ollama: "Ollama",
};

/** A model name of each provider, shown in the empty field. */
const EXAMPLES: Record<string, string> = {
  anthropic: "claude-sonnet-5-5",
  openai: "gpt-4.1-mini",
  gemini: "gemini-3.5-flash-lite",
  ollama: "qwen3:8b",
};

/** The translation model, the Ollama address and API keys. Opens in the
 *  main area (no modal); Escape closes it (App). Keys go to the OS keychain and are never
 *  shown again: the screen only knows whether one is set. `children` are sections of their
 *  own (language, version), shown first even when the settings cannot be read. */
export function Settings({ api, children }: { api: SettingsApi; children?: ReactNode }) {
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
      {children}
      {loadError && <p className="notice">{loadError}</p>}
      {settings && (
        <>
          <section>
            <h2 className="field-label">{t("settings.models")}</h2>
            <p className="hint">{t("settings.modelsHint")}</p>
            <ModelRow
              // Up to 0.1.1 a cheaper model could be chosen alone; it is used until another is.
              api={api}
              legend={t("settings.model")}
              keySet={(p) => settings.keys.find((k) => k.provider === p)?.set ?? true}
              value={settings.careful ?? settings.draft ?? null}
              onSave={(model) => api.setModel("careful", model).then(reload)}
            />
            <p className="hint">{t("settings.reviewHint")}</p>
            <ModelRow
              api={api}
              legend={t("settings.reviewModel")}
              unset={t("settings.sameModel")}
              keySet={(p) => settings.keys.find((k) => k.provider === p)?.set ?? true}
              value={settings.review ?? null}
              // The same provider as the translation model at first: its key is likely set.
              defaultProvider={splitModel(settings.careful ?? settings.draft ?? "openai::")[0]}
              onSave={(model) => api.setReviewModel(model).then(reload)}
              onClear={() => api.setReviewModel(null).then(reload)}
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
          <AgentSection load={api.agentConnection} />
          <TexSection api={api} />
        </>
      )}
    </div>
  );
}

/** Shown last in the list of models: type a name instead. */
const OTHER = "";

function ModelRow({
  api,
  legend,
  defaultProvider = "openai",
  unset,
  value,
  keySet,
  onSave,
  onClear,
}: {
  api: Pick<SettingsApi, "listModels" | "checkModel">;
  legend: string;
  /** The provider shown while no model is chosen. */
  defaultProvider?: string;
  /** What the row says while no model is chosen; "Chưa chọn" by default. */
  unset?: string;
  value: string | null;
  /** Whether a provider can be asked for its models: its key is set, or it needs none. */
  keySet: (provider: string) => boolean;
  onSave: (model: string) => Promise<unknown>;
  /** Given, a chosen model can be unchosen. */
  onClear?: () => Promise<unknown>;
}) {
  const { t } = useTranslation();
  const [current, name] = value ? splitModel(value) : [defaultProvider, ""];
  const [provider, setProvider] = useState(current);
  const [model, setModel] = useState(name);
  const [state, setState] = useState<RowState>(null);
  const [busy, setBusy] = useState(false);
  // The provider's own list; without one (no key, no network) the name is typed.
  const [offered, setOffered] = useState<{ provider: string; models: string[] } | null>(null);
  const [typing, setTyping] = useState(false);
  const askable = keySet(provider);
  useEffect(() => {
    if (!askable) return;
    let shown = true;
    api.listModels(provider).then(
      (models) => shown && setOffered({ provider, models }),
      () => {},
    );
    return () => {
      shown = false;
    };
    // `api` is a new object every render; the provider and its key say when to ask again.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [provider, askable]);
  const models = askable && offered?.provider === provider ? offered.models : [];

  const id = `${provider}::${model.trim()}`;
  const fail = (e: unknown, saved: boolean) => {
    let message = settingsMessage(String(e), t) ?? String(e);
    if (String(e) === "model_is_key") {
      setModel("");
      message = t("settings.modelIsKey");
    }
    setState({ kind: "error", message: saved ? t("settings.savedBut", { message }) : message });
  };
  const check = async (saved: boolean) => {
    setState({ kind: "note", message: t(saved ? "settings.savedChecking" : "settings.checking") });
    const start = Date.now();
    try {
      await api.checkModel(id);
      const seconds = Math.max(1, Math.round((Date.now() - start) / 1000));
      setState({ kind: "note", message: t(saved ? "settings.savedWorks" : "settings.works", { seconds }) });
    } catch (e) {
      fail(e, saved);
    }
  };
  const run = (action: () => Promise<void>) => {
    setBusy(true);
    void action().finally(() => setBusy(false));
  };
  // A name is only worth saving if it works, so saving tries it at once.
  const save = async () => {
    setState(null);
    try {
      await onSave(id);
    } catch (e) {
      fail(e, false);
      return;
    }
    await check(true);
  };
  const edit = (change: () => void) => {
    setState(null);
    change();
  };
  const clear = async () => {
    setState(null);
    try {
      await onClear?.();
      setModel("");
      setTyping(false);
    } catch (e) {
      fail(e, false);
    }
  };

  return (
    <Row
      legend={legend}
      state={state}
      status={
        value === null && (
          <span className="setting-status">{unset ?? t("settings.noModel")}</span>
        )
      }
    >
      <select
        className="tsel"
        aria-label={t("settings.provider")}
        value={provider}
        disabled={busy}
        onChange={(e) =>
          edit(() => {
            setProvider(e.target.value);
            // A name belongs to one provider.
            setModel(e.target.value === current ? name : "");
            setTyping(false);
          })
        }
      >
        {PROVIDERS.map((p) => (
          <option key={p} value={p}>
            {PROVIDER_NAMES[p]}
          </option>
        ))}
      </select>
      {models.length > 0 && !typing ? (
        <select
          className="tsel model-list"
          aria-label={t("settings.modelName")}
          value={model || "?"}
          disabled={busy}
          onChange={(e) =>
            edit(() => {
              if (e.target.value === OTHER) setTyping(true);
              else setModel(e.target.value);
            })
          }
        >
          {!model && (
            <option value="?" disabled>
              {t("settings.pickModel")}
            </option>
          )}
          {model && !models.includes(model) && (
            <option value={model}>{t("settings.notOffered", { model })}</option>
          )}
          {models.map((m) => (
            <option key={m} value={m}>
              {m}
            </option>
          ))}
          <option value={OTHER}>{t("settings.otherModel")}</option>
        </select>
      ) : (
        <input
          className="input"
          aria-label={t("settings.modelName")}
          placeholder={t("settings.modelPlaceholder", { example: EXAMPLES[provider] })}
          value={model}
          disabled={busy}
          onChange={(e) => edit(() => setModel(e.target.value))}
        />
      )}
      <button
        type="button"
        className="btn"
        disabled={busy || model.trim() === ""}
        onClick={() => run(save)}
      >
        {t("settings.save")}
      </button>
      <button
        type="button"
        className="btn"
        title={t("settings.checkHint")}
        disabled={busy || model.trim() === ""}
        onClick={() => run(() => check(false))}
      >
        {t("settings.check")}
      </button>
      {onClear && value !== null && (
        <button type="button" className="btn" disabled={busy} onClick={() => run(clear)}>
          {t("settings.useTranslationModel")}
        </button>
      )}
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
        className="btn"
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
        className="btn"
        disabled={busy || url.trim() === ""}
        onClick={() => run(() => onSave(url.trim()))}
      >
        {t("settings.save")}
      </button>
    </Row>
  );
}
