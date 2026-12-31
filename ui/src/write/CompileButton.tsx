import { useCallback, useRef, useState, type RefObject } from "react";
import { useTranslation } from "react-i18next";
import type { Engine } from "../api/generated";
import { Tooltip } from "../components/ui/tooltip-clean";
import { Icon } from "../shell/icons";
import { useDismiss } from "../shell/useDismiss";

export const ENGINES: Engine[] = ["xe_latex", "pdf_latex", "lua_latex"];
export const ENGINE_LABEL: Record<Engine, string> = {
  xe_latex: "XeLaTeX",
  pdf_latex: "pdfLaTeX",
  lua_latex: "LuaLaTeX",
};

interface Props {
  onCompile: () => void;
  busy: boolean;
  auto: boolean;
  onAuto: (on: boolean) => void;
  engine: Engine;
  onEngine: (engine: Engine) => void;
}

/** Compile, with the settings that go with it (compile on its own, the engine) in a menu
 *  beside it: they change seldom, so they take no room in the row. */
export function CompileButton({ onCompile, busy, auto, onAuto, engine, onEngine }: Props) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const area = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const close = useCallback(() => {
    setOpen(false);
    button.current?.focus();
  }, []);
  return (
    <div className="menu-wrap compile-split" ref={area}>
      <Tooltip content={t("compile.compile")} shortcut="Ctrl+Enter" side="bottom">
        <button
          type="button"
          className="ibtn compile-btn"
          aria-label={t("compile.compile")}
          onClick={onCompile}
          aria-busy={busy}
        >
          <Icon name="play" />
        </button>
      </Tooltip>
      <Tooltip content={t("compile.options")} side="bottom">
        <button
          ref={button}
          type="button"
          className="ibtn compile-more"
          aria-label={t("compile.options")}
          aria-haspopup="menu"
          aria-expanded={open}
          onClick={() => setOpen((o) => !o)}
        >
          <Icon name="chevron" size={12} />
        </button>
      </Tooltip>
      {open && (
        <CompileItems
          auto={auto}
          engine={engine}
          onPick={(pick) => {
            close();
            pick();
          }}
          onAuto={onAuto}
          onEngine={onEngine}
          onClose={close}
          area={area}
        />
      )}
    </div>
  );
}

function CompileItems({
  auto,
  engine,
  onPick,
  onAuto,
  onEngine,
  onClose,
  area,
}: {
  auto: boolean;
  engine: Engine;
  onPick: (run: () => void) => void;
  onAuto: (on: boolean) => void;
  onEngine: (engine: Engine) => void;
  onClose: () => void;
  area: RefObject<HTMLDivElement | null>;
}) {
  const { t } = useTranslation();
  useDismiss(area, onClose);
  return (
    <div className="menu" role="menu" aria-label={t("compile.options")}>
      <button
        type="button"
        role="menuitemcheckbox"
        aria-checked={auto}
        title={t("compile.autoHint")}
        autoFocus
        onClick={() => onPick(() => onAuto(!auto))}
      >
        <span className="chk" aria-hidden />
        {t("compile.auto")}
      </button>
      <hr />
      <div className="menu-cap">{t("compile.engine")}</div>
      {ENGINES.map((e) => (
        <button
          key={e}
          type="button"
          role="menuitemradio"
          aria-checked={engine === e}
          onClick={() => onPick(() => onEngine(e))}
        >
          <span className="chk" aria-hidden />
          {ENGINE_LABEL[e]}
        </button>
      ))}
    </div>
  );
}
