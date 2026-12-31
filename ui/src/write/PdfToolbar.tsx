import { useCallback, useContext, useRef, useState, type ReactNode, type RefObject } from "react";
import { createPortal } from "react-dom";
import { useTranslation } from "react-i18next";
import { Spinner } from "../components/ui/spinner-clean";
import { Tooltip } from "../components/ui/tooltip-clean";
import { Icon, type IconName } from "../shell/icons";
import { useDismiss } from "../shell/useDismiss";
import { ToolbarHostContext } from "./toolbarHost";

/** How soon a control folds into the more menu: each level hides below a fixed toolbar
 *  width (styles.css, "PDF toolbar": 1 at 760 px … 7 at 340 px). A toolbar picks levels for
 *  its own controls, least used first. */
export type Fold = 1 | 2 | 3 | 4 | 5 | 6 | 7;

export interface ToolButton {
  id: string;
  icon: IconName;
  /** Its name: the tooltip and the accessible name. */
  label: string;
  onClick: () => void;
  /** A toggle: shown pressed (`aria-pressed`) when on. */
  pressed?: boolean;
  disabled?: boolean;
  shortcut?: string;
  /** Left out: never folds. */
  fold?: Fold;
  /** After the spacer, with the PDF's own controls, instead of before it. */
  end?: boolean;
}

/** A control that is not a plain button (the engine select), folding like one. In the
 *  menu it is shown again as it is. */
export interface ToolExtra {
  id: string;
  fold: Fold;
  node: ReactNode;
  /** After the spacer, as for a button. */
  end?: boolean;
}

export interface ToolStatus {
  kind: "running" | "ok" | "failed" | "timedOut" | "info";
  text: string;
  /** Its words also in the row, beside the mark (the progress of a running translation). */
  shown?: boolean;
}

/** What a pane puts in the toolbar of the PDF view it shows; the view adds its own
 *  controls (view choice, linked scrolling, zoom). */
export interface PdfTools {
  start?: ReactNode;
  buttons?: ToolButton[];
  extras?: ToolExtra[];
  status?: ToolStatus;
  end?: ReactNode;
  /** Notices under the row that need an action (no TeX, errors): never folded. */
  below?: ReactNode;
  /** Fold levels of the view's own controls. */
  fold?: { source?: Fold; zoom?: Fold };
  /** The view's own controls (view choice, linked scrolling, zoom) after the spacer, so the
   *  row starts with the pane's (Write: the open file, compile, its state). */
  viewAtEnd?: boolean;
}

/** The status folds last. */
const STATUS_FOLD: Fold = 7;

interface Props {
  /** The toolbar's accessible name. */
  label: string;
  /** First in the row, never folds. */
  start?: ReactNode;
  buttons: ToolButton[];
  extras?: ToolExtra[];
  status?: ToolStatus;
  /** First after the spacer, never folds. */
  tail?: ReactNode;
  /** Last in the row (before the more button), never folds. */
  end?: ReactNode;
}

/** One row of icon buttons above a PDF, or above the editor when the panes give it a slot
 *  there (`ToolbarHostContext`). It never wraps: as it gets narrower, the controls with a fold
 *  level go, in order, into the more menu at its end (CSS container queries). */
export function PdfToolbar({ label, start, buttons, extras = [], status, tail, end }: Props) {
  const { t } = useTranslation();
  const [menu, setMenu] = useState(false);
  const more = useRef<HTMLButtonElement>(null);
  const wrap = useRef<HTMLDivElement>(null);
  const folding = buttons.filter((b) => b.fold !== undefined);
  const canFold = folding.length > 0 || extras.length > 0 || status !== undefined;
  const close = useCallback(() => {
    setMenu(false);
    more.current?.focus();
  }, []);
  const host = useContext(ToolbarHostContext);
  const bar = (
    <div className="pdf-toolbar" role="toolbar" aria-label={label}>
      {host?.lead}
      {start}
      {buttons.filter((b) => !b.end).map(toolIcon)}
      {extras.filter((x) => !x.end).map(toolExtra)}
      <span className="spacer" />
      {tail}
      {buttons.filter((b) => b.end).map(toolIcon)}
      {extras.filter((x) => x.end).map(toolExtra)}
      {status && (
        <span className="tool-status" data-fold={STATUS_FOLD}>
          <StatusMark status={status} />
        </span>
      )}
      {end}
      {canFold && (
        <div className="menu-wrap fold-more" ref={wrap}>
          <Tooltip content={t("toolbar.more")} side="bottom">
            <button
              ref={more}
              type="button"
              className="ibtn"
              aria-label={t("toolbar.more")}
              aria-haspopup="menu"
              aria-expanded={menu}
              onClick={() => setMenu((open) => !open)}
            >
              <Icon name="more" />
            </button>
          </Tooltip>
          {menu && (
            <FoldMenu
              label={t("toolbar.menu")}
              buttons={folding}
              extras={extras}
              status={status}
              onClose={close}
              area={wrap}
            />
          )}
        </div>
      )}
    </div>
  );
  return host ? createPortal(bar, host.el) : bar;
}

const toolIcon = (b: ToolButton) => <ToolIcon key={b.id} button={b} />;
const toolExtra = (x: ToolExtra) => (
  <span key={x.id} className="tool-extra" data-fold={x.fold}>
    {x.node}
  </span>
);

function ToolIcon({ button: b }: { button: ToolButton }) {
  const node = (
    <Tooltip content={b.label} shortcut={b.shortcut} side="bottom">
      <button
        type="button"
        className="ibtn"
        aria-label={b.label}
        aria-pressed={b.pressed}
        disabled={b.disabled}
        onClick={b.onClick}
      >
        <Icon name={b.icon} />
      </button>
    </Tooltip>
  );
  return b.fold === undefined ? (
    node
  ) : (
    <span className="tool-fold" data-fold={b.fold}>
      {node}
    </span>
  );
}

function FoldMenu({
  label,
  buttons,
  extras,
  status,
  onClose,
  area,
}: {
  label: string;
  buttons: ToolButton[];
  extras: ToolExtra[];
  status?: ToolStatus;
  onClose: () => void;
  /** The menu and its button: a press outside both closes it (the button toggles it). */
  area: RefObject<HTMLDivElement | null>;
}) {
  useDismiss(area, onClose);
  return (
    <div className="menu fold-menu" role="menu" aria-label={label}>
      {buttons.map((b) => (
        <button
          key={b.id}
          type="button"
          role={b.pressed === undefined ? "menuitem" : "menuitemcheckbox"}
          aria-checked={b.pressed}
          data-fold={b.fold}
          disabled={b.disabled}
          onClick={() => {
            b.onClick();
            onClose();
          }}
        >
          <Icon name={b.icon} />
          <span className="grow">{b.label}</span>
          {b.pressed !== undefined && (
            <span className="chk" aria-hidden>
              {b.pressed && <Icon name="check" size={10} />}
            </span>
          )}
        </button>
      ))}
      {extras.map((x) => (
        <div key={x.id} role="none" className="fold-extra" data-fold={x.fold}>
          {x.node}
        </div>
      ))}
      {status && (
        <div role="none" className="fold-status" data-fold={STATUS_FOLD}>
          {status.text}
        </div>
      )}
    </div>
  );
}

const STATUS_ICON: Record<Exclude<ToolStatus["kind"], "running">, IconName> = {
  ok: "statusOk",
  failed: "statusFailed",
  timedOut: "statusTimedOut",
  info: "statusInfo",
};

/** A small mark for a state, its words in a tooltip and for screen readers. With `toggle`
 *  it is a button too (the compile state opens its log). */
export function StatusMark({
  status,
  toggle,
}: {
  status: ToolStatus;
  toggle?: { label: string; pressed: boolean; onClick: () => void };
}) {
  const mark = status.kind === "running" ? <Spinner size={14} /> : <Icon name={STATUS_ICON[status.kind]} />;
  return (
    <>
      {toggle ? (
        <Tooltip content={`${status.text} · ${toggle.label}`} side="bottom">
          <button
            type="button"
            className={`ibtn status-mark ${status.kind}`}
            aria-label={`${toggle.label}: ${status.text}`}
            aria-pressed={toggle.pressed}
            onClick={toggle.onClick}
          >
            {mark}
          </button>
        </Tooltip>
      ) : (
        <Tooltip content={status.text} side="bottom">
          <span className={`status-mark ${status.kind}`} aria-hidden>
            {mark}
          </span>
        </Tooltip>
      )}
      {status.shown && (
        <span className="status-text" aria-hidden>
          {status.text}
        </span>
      )}
      <span className="sr" role="status">
        {status.text}
      </span>
    </>
  );
}
