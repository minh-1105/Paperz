import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Tooltip } from "../components/ui/tooltip-clean";
import { Icon, type IconName } from "./icons";
import { panelKey, quickOpenKey } from "./keys";
import type { Mode, PanelId } from "./layout";
import { useDismiss } from "./useDismiss";

/** Clicking the button of the open panel closes it; any other button opens its panel. */
export function railClick(
  state: { panel: PanelId; panelOpen: boolean },
  clicked: PanelId,
): { panel: PanelId; panelOpen: boolean } {
  if (state.panelOpen && state.panel === clicked) return { panel: clicked, panelOpen: false };
  return { panel: clicked, panelOpen: true };
}

interface Entry {
  id: PanelId;
  icon: IconName;
  label: string;
  /** The Library button's tooltip also names quick open (Ctrl+P), which finds the same things. */
  quick?: boolean;
  /** The panel has a shortcut of its own (Ctrl+Shift+E, Ctrl+Shift+F). */
  key?: "files" | "search";
}

const ENTRIES: Record<Mode, Entry[]> = {
  read: [
    { id: "library", icon: "library", label: "shell.library", quick: true },
    { id: "contents", icon: "contents", label: "shell.contents", key: "files" },
    { id: "search", icon: "search", label: "shell.search", key: "search" },
    { id: "glossary", icon: "glossary", label: "shell.glossary" },
    { id: "setAside", icon: "aside", label: "shell.setAside" },
  ],
  write: [
    { id: "library", icon: "library", label: "shell.library", quick: true },
    { id: "files", icon: "files", label: "shell.files", key: "files" },
    { id: "search", icon: "search", label: "shell.search", key: "search" },
    { id: "glossary", icon: "glossary", label: "shell.glossary" },
  ],
};

interface Props {
  mode: Mode;
  panel: PanelId;
  panelOpen: boolean;
  onPanel: (panel: PanelId) => void;
  /** Counts shown on panel buttons: pending terms, translations set aside. */
  badges?: Partial<Record<PanelId, number>>;
  /** The window is too narrow for both panes: one button with a menu instead. */
  narrow: boolean;
}

/** The side panels' buttons at the left of the top bar, or one Panels menu when narrow. */
export function PanelButtons(props: Props) {
  return props.narrow ? <PanelMenu {...props} /> : <PanelGroup {...props} />;
}

function useLabels(badges: Props["badges"]) {
  const { t } = useTranslation();
  return (entry: Entry) => {
    const count = badges?.[entry.id] ?? 0;
    const label =
      count > 0 ? t("shell.counted", { label: t(entry.label), count }) : t(entry.label);
    return { count, label };
  };
}

function PanelGroup({ mode, panel, panelOpen, onPanel, badges }: Props) {
  const { t } = useTranslation();
  const labels = useLabels(badges);
  return (
    <nav className="panel-buttons" aria-label={t("shell.tools")}>
      {ENTRIES[mode].map((entry) => {
        const { count, label } = labels(entry);
        const tip = entry.quick
          ? t("shell.libraryQuick", { key: quickOpenKey() })
          : entry.key
            ? t("shell.withKey", { label, key: panelKey(entry.key) })
            : label;
        return (
          <Tooltip key={entry.id} content={tip} side="bottom">
            <button
              type="button"
              className="ibtn"
              aria-pressed={panelOpen && panel === entry.id}
              aria-label={label}
              // The click opens the panel; focus stays where it was (the editor) until then.
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => onPanel(entry.id)}
            >
              <Icon name={entry.icon} size={18} />
              {count > 0 && (
                <span className="badge" aria-hidden>
                  {count > 99 ? "99+" : count}
                </span>
              )}
            </button>
          </Tooltip>
        );
      })}
    </nav>
  );
}

function PanelMenu({ mode, panel, panelOpen, onPanel, badges }: Props) {
  const { t } = useTranslation();
  const labels = useLabels(badges);
  const [open, setOpen] = useState(false);
  const close = useCallback(() => setOpen(false), []);
  const counted = ENTRIES[mode].some((entry) => (badges?.[entry.id] ?? 0) > 0);
  const name = counted ? t("shell.panelsCounted") : t("shell.panels");
  return (
    <div className="menu-wrap panel-menu">
      <Tooltip content={name} side="bottom">
        <button
          type="button"
          className="ibtn"
          aria-label={name}
          aria-haspopup="menu"
          aria-expanded={open}
          onClick={() => setOpen((o) => !o)}
        >
          <Icon name="panel" size={18} />
          {counted && <span className="dot" aria-hidden />}
        </button>
      </Tooltip>
      {open && (
        <Menu onClose={close}>
          {ENTRIES[mode].map((entry) => (
            <button
              key={entry.id}
              type="button"
              role="menuitemradio"
              aria-checked={panelOpen && panel === entry.id}
              onClick={() => {
                onPanel(entry.id);
                close();
              }}
            >
              <span className="chk" aria-hidden />
              <Icon name={entry.icon} size={14} />
              {labels(entry).label}
            </button>
          ))}
        </Menu>
      )}
    </div>
  );
}

/** The menu under the Panels button: it closes on a press outside the button and itself, and
 *  on Escape (which then goes no further), as the Layout menu does. */
function Menu({ onClose, children }: { onClose: () => void; children: ReactNode }) {
  const ref = useRef<HTMLDivElement>(null);
  const area = useRef<HTMLElement | null>(null);
  useEffect(() => {
    area.current = ref.current?.parentElement ?? ref.current;
  });
  useDismiss(area, onClose);
  return (
    <div className="menu" role="menu" ref={ref}>
      {children}
    </div>
  );
}
