import { useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import { Icon } from "./icons";
import { useDismiss } from "./useDismiss";
import type { Layout } from "./layout";

/** A pane name inside a sentence: "Bản dịch" → "bản dịch", but an acronym ("PDF") stays. */
function inSentence(name: string): string {
  const [first, second] = name;
  if (!first || (second && second === second.toLocaleUpperCase() && second !== second.toLocaleLowerCase()))
    return name;
  return first.toLocaleLowerCase() + name.slice(1);
}

interface Props {
  layout: Layout;
  onLayout: (layout: Layout) => void;
  panelOpen: boolean;
  onTogglePanel: () => void;
  /** The panes as shown, left then right. */
  paneNames: [string, string];
  /** Read mode only: swap original and translation. */
  onSwap?: () => void;
  onClose: () => void;
  /** The window is too narrow for both panes. */
  narrow?: boolean;
}

/** The Layout menu under its button in the top bar. It closes on a choice, on a press
 *  outside its button and itself, and on Escape (which then goes no further). */
export function LayoutMenu({
  layout,
  onLayout,
  panelOpen,
  onTogglePanel,
  paneNames,
  onSwap,
  onClose,
  narrow = false,
}: Props) {
  const { t } = useTranslation();
  const ref = useRef<HTMLDivElement>(null);

  // Presses on the Layout button (the menu's parent) are left to that button.
  const area = useRef<HTMLElement | null>(null);
  useEffect(() => {
    area.current = ref.current?.parentElement ?? ref.current;
  });
  useDismiss(area, onClose);

  const [left, right] = paneNames;
  const choose = (next: Layout) => {
    onLayout(next);
    onClose();
  };
  const radio = (value: Layout, label: string) => (
    <button
      type="button"
      role="menuitemradio"
      aria-checked={layout === value}
      disabled={narrow && value === "both"}
      title={narrow && value === "both" ? t("shell.bothTooNarrow") : undefined}
      onClick={() => choose(value)}
    >
      <span className="chk" aria-hidden />
      {label}
    </button>
  );

  return (
    <div className="menu" role="menu" ref={ref}>
      <div className="menu-cap">{t("shell.show")}</div>
      {radio("both", t("shell.both", { left, right }))}
      {radio("left", t("shell.only", { name: inSentence(left) }))}
      {radio("right", t("shell.only", { name: inSentence(right) }))}
      <hr />
      <button
        type="button"
        role="menuitemcheckbox"
        aria-checked={panelOpen}
        onClick={() => {
          onTogglePanel();
          onClose();
        }}
      >
        <span className="chk" aria-hidden />
        {t("shell.sidePanel")}
      </button>
      {onSwap && (
        <button
          type="button"
          role="menuitem"
          onClick={() => {
            onSwap();
            onClose();
          }}
        >
          <Icon name="swap" size={14} />
          {t("shell.swap")}
        </button>
      )}
    </div>
  );
}
