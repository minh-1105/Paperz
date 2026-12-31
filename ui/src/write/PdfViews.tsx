import { useEffect, useRef, useState, type ReactNode, type RefObject } from "react";
import { useTranslation } from "react-i18next";
import type { PdfSpot } from "../api/generated";
import { SegmentedControl } from "../components/ui/segmented-control-clean";
import { Spinner } from "../components/ui/spinner-clean";
import { Blank } from "../shell/Blank";
import { Icon, type IconName } from "../shell/icons";
import type { AsyncState } from "../useAsync";
import {
  PdfPages,
  ZoomBar,
  type PagePoint,
  type PdfJump,
  type PdfMemory,
  type PdfPagesHandle,
  useZoom,
} from "./PdfView";
import type { PdfChoice } from "./pdfPlace";
import { PdfToolbar, type PdfTools, type ToolButton } from "./PdfToolbar";

interface Props {
  view: PdfChoice;
  onView: (view: PdfChoice) => void;
  /** The compiled translation, or `null` before one; then `empty` stands in its place. */
  translated: Uint8Array | null;
  empty: ReactNode;
  original: AsyncState<Uint8Array | null>;
  onRetry: () => void;
  /** The PDF has the whole width: the source is hidden. */
  wide?: boolean;
  onWide?: (wide: boolean) => void;
  target?: { spot: PdfSpot; seq: number } | null;
  onPick?: (point: PagePoint) => void;
  pointRef?: RefObject<(() => PagePoint | null) | null>;
  /** The pane's own controls, in the one toolbar row above the pages. */
  tools?: PdfTools;
  /** The window is too narrow for both: that choice is off. */
  narrow?: boolean;
  /** Whether a page of one side is the same page of the other: the two can then scroll
   *  together. Not so for an original from disk, typeset on its own. */
  pageLinked?: boolean;
  /** For an original on disk, typeset on its own: a section to go to in it, what to do
   *  when its bookmarks lack it, and a SyncTeX place to show in it. */
  originalJump?: PdfJump | null;
  onJumpMissed?: () => void;
  originalTarget?: { spot: PdfSpot; seq: number } | null;
  /** The original's files are no longer on disk: picks their folder again. */
  onChooseAgain?: () => void;
}

/** The PDF of a project in a paper's own layout: the translation, the original, or both,
 *  original left. Each has its own zoom (buttons, or Ctrl + wheel over it; dragging with the left button moves it); with
 *  `pageLinked` both scroll to the same place on the page together unless unlinked. Changing
 *  the view keeps the page.
 *  Side by side, each side's name and zoom sit over its pages. */
export function PdfViews(props: Props) {
  const { t } = useTranslation();
  const { view, translated, original, tools = {}, pageLinked = true } = props;
  const originalZoom = useZoom();
  const translatedZoom = useZoom();
  const [linkOn, setLinked] = useState(true);
  const linked = pageLinked && linkOn;
  const memory = useRef<PdfMemory>({ place: null, seq: null });
  // An original not linked by page keeps its own place, and counts its own jumps.
  const originalMemory = useRef<PdfMemory>({ place: null, seq: null });
  const left = useRef<PdfPagesHandle>(null);
  const right = useRef<PdfPagesHandle>(null);
  const both = view === "both";
  const atEnd = tools.viewAtEnd ?? false;

  const link = (on: boolean) => {
    setLinked(on);
    const place = right.current?.place();
    if (on && place) left.current?.goTo(place);
  };

  const own: ToolButton[] = both
    ? [
        ...(pageLinked
          ? [
              {
                id: "link",
                icon: "link" as const,
                label: t("compare.linked"),
                pressed: linked,
                onClick: () => link(!linked),
                end: atEnd,
              },
            ]
          : []),
        ...(props.onWide
          ? [
              {
                id: "source",
                icon: props.wide ? ("showSource" as const) : ("hideSource" as const),
                label: props.wide ? t("compare.showSource") : t("compare.hideSource"),
                onClick: () => props.onWide?.(!props.wide),
                fold: tools.fold?.source ?? 4,
                end: atEnd,
              },
            ]
          : []),
      ]
    : [];
  const single = view === "original" ? originalZoom : translatedZoom;
  const zoom = both
    ? []
    : [{ id: "zoom", fold: tools.fold?.zoom ?? 6, end: atEnd, node: <SideZoom zoom={single} /> }];
  const choice = (value: PdfChoice, icon: IconName, label: string) => ({
    value,
    ariaLabel: label,
    disabled: props.narrow && value === "both",
    icon: (
      <span className="seg-icon" title={label}>
        <Icon name={icon} />
      </span>
    ),
  });

  const views = (
    <SegmentedControl<PdfChoice>
      variant="tray"
      size="sm"
      aria-label={t("compare.view")}
      value={view}
      onChange={props.onView}
      options={[
        choice("original", "original", t("compare.original")),
        choice("translated", "translated", t("compare.translated")),
        choice("both", "sideBySide", t("compare.both")),
      ]}
    />
  );

  return (
    <div className="pdf-view">
      <PdfToolbar
        label={t("toolbar.pdf")}
        start={
          atEnd ? (
            tools.start
          ) : (
            <>
              {tools.start}
              {views}
            </>
          )
        }
        tail={atEnd ? views : undefined}
        buttons={[...own, ...(tools.buttons ?? [])]}
        extras={[...(tools.extras ?? []), ...zoom]}
        status={tools.status}
        end={tools.end}
      />
      {tools.below}
      <div className="pdf-sides">
        {view !== "translated" && (
          <Side key="original" name={t("compare.original")} zoom={both ? originalZoom : null}>
            {original.status === "done" && original.value ? (
              <PdfPages
                bytes={original.value}
                zoom={originalZoom.zoom}
                onScale={originalZoom.setScale}
                onWheelZoom={originalZoom.wheel}
                onPlace={(place) => linked && right.current?.goTo(place)}
                handleRef={left}
                memoryRef={pageLinked ? memory : originalMemory}
                jump={props.originalJump}
                onJumpMissed={props.onJumpMissed}
                target={props.originalTarget}
              />
            ) : original.status === "failed" && original.message === "original_missing" &&
              props.onChooseAgain ? (
              <Blank
                icon="read"
                title={t("compare.originalMissing")}
                action={
                  <button type="button" className="btn" onClick={props.onChooseAgain}>
                    {t("compare.chooseAgain")}
                  </button>
                }
              />
            ) : original.status === "failed" ? (
              <Blank
                icon="read"
                title={t("compare.none")}
                text={why(original.message, t)}
                action={
                  <button type="button" className="btn" onClick={props.onRetry}>
                    {t("compare.retry")}
                  </button>
                }
              />
            ) : (
              <p className="compile-status" role="status">
                <Spinner size={12} /> {t("compare.loading")}
              </p>
            )}
          </Side>
        )}
        {view !== "original" && (
          <Side key="translated" name={t("compare.translated")} zoom={both ? translatedZoom : null}>
            {translated ? (
              <PdfPages
                bytes={translated}
                zoom={translatedZoom.zoom}
                onScale={translatedZoom.setScale}
                onWheelZoom={translatedZoom.wheel}
                onPlace={(place) => linked && left.current?.goTo(place)}
                handleRef={right}
                memoryRef={memory}
                target={props.target}
                onPick={props.onPick}
                pointRef={props.pointRef}
              />
            ) : (
              props.empty
            )}
          </Side>
        )}
      </div>
    </div>
  );
}

/** How long after the last scroll a side's name and zoom come back. */
const SCROLL_QUIET_MS = 600;

/** One side, named for screen readers; side by side (`zoom` given), its name and zoom over
 *  the top of its pages, faint while they scroll. */
function Side({
  name,
  zoom,
  children,
}: {
  name: string;
  zoom: ReturnType<typeof useZoom> | null;
  children: ReactNode;
}) {
  const [scrolling, setScrolling] = useState(false);
  const timer = useRef(0);
  useEffect(() => () => window.clearTimeout(timer.current), []);
  const onScroll = () => {
    setScrolling(true);
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => setScrolling(false), SCROLL_QUIET_MS);
  };
  return (
    <section className="pdf-side" aria-label={name} onScrollCapture={zoom ? onScroll : undefined}>
      {zoom && (
        <div className={scrolling ? "pdf-side-over scrolling" : "pdf-side-over"}>
          <span className="pdf-side-name" aria-hidden>
            {name}
          </span>
          <SideZoom zoom={zoom} />
        </div>
      )}
      {children}
    </section>
  );
}

function SideZoom({ zoom }: { zoom: ReturnType<typeof useZoom> }) {
  return <ZoomBar zoom={zoom.zoom} scale={zoom.scale} onZoom={zoom.setZoom} />;
}

const REASONS = ["paper_missing", "no_tex", "does_not_compile", "timed_out", "original_too_large"] as const;

/** The reason there is no original, from the command's code. */
function why(code: string, t: ReturnType<typeof useTranslation>["t"]): string {
  const known = REASONS.find((r) => r === code);
  if (known) return t(`compare.why.${known}`);
  if (code.startsWith("tool_missing:")) {
    return t("compare.why.tool_missing", { program: code.slice("tool_missing:".length) });
  }
  if (code.startsWith("refused:")) {
    return t("compare.why.refused", { where: code.slice("refused:".length) });
  }
  return t("compare.why.other", { message: code });
}
