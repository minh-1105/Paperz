import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import type { Distribution, Engine, TexSettings, TexStatus } from "../api/generated";
import { Icon } from "../shell/icons";
import { Row, useRowAction } from "./Row";

const ENGINE_NAMES: Record<Engine, string> = {
  pdf_latex: "pdfLaTeX",
  xe_latex: "XeLaTeX",
  lua_latex: "LuaLaTeX",
};

const DISTRIBUTION_KEYS: Record<Distribution, string> = {
  miktex: "tex.miktex",
  tex_live: "tex.texLive",
  tectonic: "tex.tectonic",
};

/** The programs a LaTeX project may need, and whether `status` has each. */
function programs(status: TexStatus): [string, boolean][] {
  return [
    ...(Object.keys(ENGINE_NAMES) as Engine[]).map(
      (e): [string, boolean] => [ENGINE_NAMES[e], status.engines.includes(e)],
    ),
    ["BibTeX", status.bibtex],
    ["Biber", status.biber],
    ["SyncTeX", status.synctex],
  ];
}

interface Api {
  loadTex: () => Promise<TexSettings>;
  rediscoverTex: () => Promise<TexSettings>;
  setCompileTimeout: (secs: number) => Promise<void>;
}

/** The TeX the app compiles with (MiKTeX or TeX Live found on the machine, else the Tectonic
 *  shipped with the app), how to look again after installing one, and the compile timeout. */
export function TexSection({ api }: { api: Api }) {
  const { t } = useTranslation();
  const [tex, setTex] = useState<TexSettings | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [looking, setLooking] = useState(true);

  const settle = (answer: Promise<TexSettings>) => {
    answer.then(
      (found) => {
        setTex(found);
        setError(null);
        setLooking(false);
      },
      (e: unknown) => {
        setError(String(e));
        setLooking(false);
      },
    );
  };
  useEffect(() => {
    settle(api.loadTex());
    // Look once when Settings opens.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const install = tex?.status.install ?? null;
  return (
    <section>
      <h2 className="field-label">TeX</h2>
      <p className="hint">{t("tex.hint")}</p>
      <fieldset className="setting-row" aria-busy={looking}>
        <legend>{t("tex.found")}</legend>
        {tex && install && (
          <>
            <p className="tex-install">
              {t(DISTRIBUTION_KEYS[install.distribution], { version: install.version })}
            </p>
            {install.distribution === "tectonic" ? (
              <p className="hint">{t("tex.tectonicHint")}</p>
            ) : (
              <p className="tex-dir">{install.bin_dir}</p>
            )}
            <ul className="tex-programs">
              {programs(tex.status).map(([name, present]) => (
                <li key={name} className={present ? "on" : "off"}>
                  <span className="mark" aria-hidden>
                    {present ? <Icon name="check" size={12} /> : "–"}
                  </span>
                  {name}
                  <span className="sr">{t(present ? "tex.present" : "tex.absent")}</span>
                </li>
              ))}
            </ul>
          </>
        )}
        {tex && !install && <p className="tex-missing">{t("tex.notFound")}</p>}
        {error && (
          <p className="setting-error" role="alert">
            {error}
          </p>
        )}
        <div className="setting-line">
          <button
            type="button"
            className="btn"
            disabled={looking}
            onClick={() => {
              setLooking(true);
              settle(api.rediscoverTex());
            }}
          >
            {t(looking ? "tex.looking" : "tex.lookAgain")}
          </button>
        </div>
      </fieldset>
      {tex && <TimeoutRow value={tex.timeout_secs} onSave={api.setCompileTimeout} />}
    </section>
  );
}

function TimeoutRow({
  value,
  onSave,
}: {
  value: number;
  onSave: (secs: number) => Promise<void>;
}) {
  const { t } = useTranslation();
  const [secs, setSecs] = useState(String(value));
  const [state, busy, run] = useRowAction();
  const parsed = Number(secs);
  return (
    <Row legend={t("tex.timeout")} state={state}>
      <input
        className="input narrow"
        type="number"
        inputMode="numeric"
        aria-label={t("tex.timeoutSeconds")}
        value={secs}
        onChange={(e) => setSecs(e.target.value)}
      />
      <span className="setting-status">{t("tex.seconds")}</span>
      <button
        type="button"
        className="btn solid"
        disabled={busy || !Number.isInteger(parsed) || parsed <= 0}
        onClick={() => run(() => onSave(parsed))}
      >
        {t("settings.save")}
      </button>
    </Row>
  );
}
