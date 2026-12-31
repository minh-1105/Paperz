import { useCallback, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Brand } from "../Brand";
import { SegmentedControl } from "../components/ui/segmented-control-clean";
import { Tooltip } from "../components/ui/tooltip-clean";
import { WindowControls, type WindowActions } from "../WindowControls";
import { Icon } from "./icons";
import type { Layout, Mode, PanelId } from "./layout";
import { LayoutMenu } from "./LayoutMenu";
import { PanelButtons } from "./PanelButtons";

interface Props {
  title: string;
  mode: Mode;
  onMode: (mode: Mode) => void;
  /** The side panel chosen, and whether it is open. */
  panel: PanelId;
  panelOpen: boolean;
  onPanel: (panel: PanelId) => void;
  /** Counts shown on panel buttons: pending terms, translations set aside. */
  badges?: Partial<Record<PanelId, number>>;
  /** For the Layout menu's side-panel item. */
  onTogglePanel: () => void;
  /** Settings is open in the main area. */
  settingsOpen: boolean;
  onSettings: () => void;
  layout: Layout;
  onLayout: (layout: Layout) => void;
  paneNames: [string, string];
  onSwap?: () => void;
  /** The mode's own view switch, beside the mode switch. */
  view?: ReactNode;
  /** Shown before the Layout button, e.g. the PDF tag of a paper read from a PDF. */
  tag?: ReactNode;
  /** The mode's actions, before the Layout button. */
  actions?: ReactNode;
  windowActions: WindowActions;
  /** The window is too narrow for both panes. */
  narrow?: boolean;
}

/** The app's title bar (the window has none of its own): it moves the window when dragged
 *  and zooms it on double-click, through `data-tauri-drag-region`. */
export function TopBar({
  title,
  mode,
  onMode,
  panel,
  panelOpen,
  onPanel,
  badges,
  onTogglePanel,
  settingsOpen,
  onSettings,
  layout,
  onLayout,
  paneNames,
  onSwap,
  view,
  tag,
  actions,
  windowActions,
  narrow,
}: Props) {
  const { t } = useTranslation();
  const [menuOpen, setMenuOpen] = useState(false);
  const closeMenu = useCallback(() => setMenuOpen(false), []);

  return (
    <header className="topbar" data-tauri-drag-region>
      <Brand />
      <PanelButtons
        mode={mode}
        panel={panel}
        panelOpen={panelOpen}
        onPanel={onPanel}
        badges={badges}
        narrow={narrow ?? false}
      />
      <SegmentedControl<Mode>
        className="topbar-mode"
        variant="tray"
        aria-label={t("shell.mode")}
        value={mode}
        onChange={onMode}
        options={[
          {
            value: "read",
            ariaLabel: t("shell.read"),
            label: <span className="mode-label">{t("shell.read")}</span>,
            icon: (
              <span className="seg-icon" title={t("shell.read")}>
                <Icon name="read" />
              </span>
            ),
          },
          {
            value: "write",
            ariaLabel: t("shell.write"),
            label: <span className="mode-label">{t("shell.write")}</span>,
            icon: (
              <span className="seg-icon" title={t("shell.write")}>
                <Icon name="write" />
              </span>
            ),
          },
        ]}
      />
      {view}
      <span className="topbar-title" data-tauri-drag-region title={title}>
        {title}
      </span>
      <span className="grow" data-tauri-drag-region />
      {tag}
      {actions}
      <div className="menu-wrap">
        <button
          type="button"
          className="tbtn"
          title={t("shell.layout")}
          aria-haspopup="menu"
          aria-expanded={menuOpen}
          onClick={() => setMenuOpen((open) => !open)}
        >
          <Icon name="layout" />
          <span className="tbtn-label">{t("shell.layout")}</span>
          <Icon name="chevron" size={12} />
        </button>
        {menuOpen && (
          <LayoutMenu
            layout={layout}
            onLayout={onLayout}
            panelOpen={panelOpen}
            onTogglePanel={onTogglePanel}
            paneNames={paneNames}
            onSwap={onSwap}
            onClose={closeMenu}
            narrow={narrow}
          />
        )}
      </div>
      <Tooltip content={t("settings.title")} side="bottom">
        <button
          type="button"
          className="ibtn topbar-settings"
          aria-pressed={settingsOpen}
          aria-label={t("settings.title")}
          onClick={onSettings}
        >
          <Icon name="settings" size={18} />
        </button>
      </Tooltip>
      <WindowControls actions={windowActions} />
    </header>
  );
}
