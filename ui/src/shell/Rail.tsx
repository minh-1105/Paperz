import { useTranslation } from "react-i18next";
import { Tooltip } from "../components/ui/tooltip-clean";
import { Icon, type IconName } from "./icons";
import type { Mode, PanelId } from "./layout";

/** Clicking the icon of the open panel closes it; any other icon opens its panel. */
export function railClick(
  state: { panel: PanelId; panelOpen: boolean },
  clicked: PanelId,
): { panel: PanelId; panelOpen: boolean } {
  if (state.panelOpen && state.panel === clicked) return { panel: clicked, panelOpen: false };
  return { panel: clicked, panelOpen: true };
}

/** The Library button's tooltip also names quick open (Ctrl+P), which finds the same things. */
const QUICK = { tip: "shell.libraryQuick", keys: "Control+P" };

const ENTRIES: Record<
  Mode,
  { id: PanelId; icon: IconName; label: string; shortcut?: typeof QUICK }[]
> = {
  read: [
    { id: "library", icon: "library", label: "shell.library", shortcut: QUICK },
    { id: "contents", icon: "contents", label: "shell.contents" },
    { id: "search", icon: "search", label: "shell.search" },
    { id: "glossary", icon: "glossary", label: "shell.glossary" },
    { id: "setAside", icon: "aside", label: "shell.setAside" },
  ],
  write: [
    { id: "library", icon: "library", label: "shell.library", shortcut: QUICK },
    { id: "files", icon: "files", label: "shell.files" },
    { id: "search", icon: "search", label: "shell.search" },
    { id: "glossary", icon: "glossary", label: "shell.glossary" },
  ],
};

interface Props {
  mode: Mode;
  panel: PanelId;
  panelOpen: boolean;
  onPanel: (panel: PanelId) => void;
  /** Counts shown on panel icons: pending terms, translations set aside. */
  badges?: Partial<Record<PanelId, number>>;
  /** Settings is open in the main area. */
  settingsOpen: boolean;
  onSettings: () => void;
}

/** The 48 px column of panel icons at the left edge. */
export function Rail({
  mode,
  panel,
  panelOpen,
  onPanel,
  badges,
  settingsOpen,
  onSettings,
}: Props) {
  const { t } = useTranslation();
  return (
    <nav className="rail" aria-label={t("shell.tools")}>
      {ENTRIES[mode].map((entry) => {
        const count = badges?.[entry.id] ?? 0;
        const label = count > 0 ? t("shell.counted", { label: t(entry.label), count }) : t(entry.label);
        return (
          <Tooltip
            key={entry.id}
            content={entry.shortcut ? t(entry.shortcut.tip) : label}
            side="right"
          >
            <button
              type="button"
              aria-pressed={panelOpen && panel === entry.id}
              aria-label={label}
              aria-keyshortcuts={entry.shortcut?.keys}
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
      <span className="sp" />
      <Tooltip content={t("settings.title")} side="right">
        <button
          type="button"
          aria-pressed={settingsOpen}
          aria-label={t("settings.title")}
          onClick={onSettings}
        >
          <Icon name="settings" size={18} />
        </button>
      </Tooltip>
    </nav>
  );
}
