import { useRef, useState, type ReactNode, type RefObject } from "react";
import { useTranslation } from "react-i18next";
import type { PdfSpot } from "../api/generated";
import { SegmentedControl } from "../components/ui/segmented-control-clean";
import { Spinner } from "../components/ui/spinner-clean";
import { Blank } from "../shell/Blank";
import type { AsyncState } from "../useAsync";
import {
  PdfPages,
  ZoomBar,
  type PagePoint,
  type PdfMemory,
  type PdfPagesHandle,
  useZoom,
} from "./PdfView";
import type { PdfChoice } from "./pdfPlace";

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
}

/** The PDF of a project in a paper's own layout: the translation, the original, or both,
 *  original left. Each has its own zoom (buttons, or the wheel over it with the left button held; dragging moves it); both scroll to
 *  the same place on the page together unless unlinked. Changing the view keeps the page. */
export function PdfViews(props: Props) {
  const { t } = useTranslation();
  const { view, translated, original } = props;
  const originalZoom = useZoom();
  const translatedZoom = useZoom();
  const [linked, setLinked] = useState(true);
  const memory = useRef<PdfMemory>({ place: null, seq: null });
  const left = useRef<PdfPagesHandle>(null);
  const right = useRef<PdfPagesHandle>(null);
  const both = view === "both";

  const link = (on: boolean) => {
    setLinked(on);
    const place = right.current?.place();
    if (on && place) left.current?.goTo(place);
  };

  return (
    <div className="pdf-view">
      <div className="pdf-bar">
        <SegmentedControl<PdfChoice>
          variant="tray"
          size="sm"
          aria-label={t("compare.view")}
          value={view}
          onChange={props.onView}
          options={[
            { value: "translated", label: t("compare.translated") },
            { value: "original", label: t("compare.original") },
            { value: "both", label: t("compare.both") },
          ]}
        />
        {!both && <SideZoom zoom={view === "original" ? originalZoom : translatedZoom} />}
        {both && (
          <label className="check" title={t("compare.linkedHint")}>
            <input type="checkbox" checked={linked} onChange={(e) => link(e.target.checked)} />
            {t("compare.linked")}
          </label>
        )}
        {both && props.onWide && (
          <button
            type="button"
            className="mini"
            onClick={() => props.onWide?.(!props.wide)}
          >
            {props.wide ? t("compare.showSource") : t("compare.hideSource")}
          </button>
        )}
      </div>
      <div className="pdf-sides">
        {view !== "translated" && (
          <section key="original" className="pdf-side" aria-label={t("compare.original")}>
            {both && (
              <div className="pdf-side-head">
                <h3 className="pdf-side-name">{t("compare.original")}</h3>
                <SideZoom zoom={originalZoom} />
              </div>
            )}
            {original.status === "done" && original.value ? (
              <PdfPages
                bytes={original.value}
                zoom={originalZoom.zoom}
                onScale={originalZoom.setScale}
                onWheelZoom={originalZoom.wheel}
                onPlace={(place) => linked && right.current?.goTo(place)}
                handleRef={left}
                memoryRef={memory}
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
          </section>
        )}
        {view !== "original" && (
          <section key="translated" className="pdf-side" aria-label={t("compare.translated")}>
            {both && (
              <div className="pdf-side-head">
                <h3 className="pdf-side-name">{t("compare.translated")}</h3>
                <SideZoom zoom={translatedZoom} />
              </div>
            )}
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
          </section>
        )}
      </div>
    </div>
  );
}

function SideZoom({ zoom }: { zoom: ReturnType<typeof useZoom> }) {
  return <ZoomBar zoom={zoom.zoom} scale={zoom.scale} onZoom={zoom.setZoom} />;
}

const REASONS = ["paper_missing", "no_tex", "does_not_compile", "timed_out"] as const;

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
