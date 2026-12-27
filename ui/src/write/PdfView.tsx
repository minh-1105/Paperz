import {
  useCallback,
  useEffect,
  useImperativeHandle,
  useLayoutEffect,
  useRef,
  useState,
  type MouseEvent,
  type ReactNode,
  type RefObject,
} from "react";
import type { PdfSpot } from "../api/generated";
import { useTranslation } from "react-i18next";
import { Tooltip } from "../components/ui/tooltip-clean";
import { Icon, type IconName } from "../shell/icons";
import { PdfToolbar, type PdfTools } from "./PdfToolbar";
import { openLink } from "../api/commands";
import { loadPdf, type PdfDest, type PdfDoc, type PdfLink, type PdfOutlineItem, type PdfPage } from "./pdfjs";
import { anchorAt, placeOf, scrollToAnchor, scrollToPlace, type PdfAnchor, type PdfPlace } from "./pdfPlace";
import { firstBookmark } from "./sectionLink";

/** Zoom levels the − and + buttons step through. */
export const ZOOM_STEPS = [0.5, 0.75, 1, 1.25, 1.5, 2, 3];
/** Room left around the page when fitting the width. */
const FIT_MARGIN = 32;

export type Zoom = "fit" | number;

/** The next zoom step above (`dir` 1) or below (-1) `scale`. */
export function stepZoom(scale: number, dir: 1 | -1): number {
  const steps = dir === 1 ? ZOOM_STEPS : [...ZOOM_STEPS].reverse();
  const first = ZOOM_STEPS[0] ?? 1;
  const last = ZOOM_STEPS[ZOOM_STEPS.length - 1] ?? 1;
  return steps.find((s) => (dir === 1 ? s > scale + 0.01 : s < scale - 0.01)) ?? (dir === 1 ? last : first);
}

const ZOOM_MIN = ZOOM_STEPS[0] ?? 1;
const ZOOM_MAX = ZOOM_STEPS[ZOOM_STEPS.length - 1] ?? 1;

/** `scale` kept within the zoom steps' range. */
function clampZoom(scale: number): number {
  return Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, scale));
}

/** `scale` times `factor`, kept within the zoom steps' range, to a hundredth. */
export function zoomBy(scale: number, factor: number): number {
  return Math.round(clampZoom(scale * factor) * 100) / 100;
}

/** Whether zooming `scale` by `factor` changes anything: not at that end of the range. */
export function zoomMoves(scale: number, factor: number): boolean {
  return factor > 1 ? scale < ZOOM_MAX : factor < 1 ? scale > ZOOM_MIN : false;
}

/** How far the pointer may move between press and release for a click on a link to count. */
const CLICK_SLOP = 4;
/** Room left above a place a link leads to. */
const JUMP_MARGIN = 8;
/** How many places "back" remembers. */
const TRAIL_LENGTH = 20;

/** How long the zoom must stay put before the pages are drawn again at the new size. */
const REDRAW_AFTER_MS = 150;
/** How much one notch of the wheel (deltaY 100) zooms: about 20%. */
const WHEEL_ZOOM = 0.0018;
/** A touchpad pinch comes as Ctrl + wheel events with deltaY = −100 · ln(scale) (Chromium):
 *  with this, the pages grow as much as the fingers spread. */
const PINCH_ZOOM = 0.01;

/** The zoom factor of one Ctrl + wheel event: a notch of a mouse wheel, or part of a pinch on
 *  a touchpad (`pinch`: Ctrl is in the event but not held on the keyboard, as pdf.js tells
 *  them apart). */
export function wheelFactor(deltaY: number, pinch: boolean): number {
  return Math.exp(-deltaY * (pinch ? PINCH_ZOOM : WHEEL_ZOOM));
}

/** The zoom of one PDF: what was asked for, what it came to, and Ctrl + wheel or a pinch. */
export function useZoom() {
  const [zoom, setZoomTo] = useState<Zoom>("fit");
  const [scale, setScale] = useState(1);
  /** The scale shown, for wheel events that come before the next render. */
  const shownScale = useRef(1);
  useEffect(() => {
    shownScale.current = scale;
  }, [scale]);
  /** The wheel's zoom before rounding, so that the many small steps of a pinch add up; any
   *  other change of zoom starts again from what is shown. */
  const exact = useRef<number | null>(null);
  const setZoom = useCallback((next: Zoom) => {
    exact.current = null;
    setZoomTo(next);
  }, []);
  const wheel = useCallback((factor: number) => {
    const next = clampZoom((exact.current ?? shownScale.current) * factor);
    exact.current = next;
    setZoomTo(Math.round(next * 100) / 100);
  }, []);
  return { zoom, setZoom, scale, setScale, wheel };
}

/** A point on a page, in PDF points from its top-left corner. */
export interface PagePoint {
  page: number;
  x: number;
  y: number;
}

/** What outlives a `PdfPages`: where it was scrolled to, and the last SyncTeX place and
 *  jump shown. */
export interface PdfMemory {
  place: PdfPlace | null;
  seq: number | null;
  jumpSeq?: number;
}

/** A bookmark to go to: the `nth` (from 0) with this title, else the first of `also` that
 *  has one; a new `seq` asks again. */
export interface PdfJump {
  title: string;
  nth: number;
  seq: number;
  also?: { title: string; nth: number }[];
}

/** For keeping two PDFs together. */
export interface PdfPagesHandle {
  place: () => PdfPlace | null;
  /** Scrolls there without reporting it through `onPlace`. */
  goTo: (place: PdfPlace) => void;
}

interface SyncProps {
  /** A place to show (SyncTeX): scrolled to and outlined; a new `seq` does it again. */
  target?: { spot: PdfSpot; seq: number } | null;
  /** A double-click on a page (to jump to the source). */
  onPick?: (point: PagePoint) => void;
  /** Set to a function giving the point a third of the way down the visible pages. */
  pointRef?: RefObject<(() => PagePoint | null) | null>;
}

/** One PDF with its toolbar (the pane's tools and its zoom); `empty` stands in for the
 *  pages while there are none. */
export function PdfView({
  bytes,
  empty,
  tools = {},
  ...sync
}: SyncProps & { bytes: Uint8Array | null; empty?: ReactNode; tools?: PdfTools }) {
  const { t } = useTranslation();
  const { zoom, setZoom, scale, setScale, wheel } = useZoom();
  const memoryRef = useRef<PdfMemory>({ place: null, seq: null });
  return (
    <div className="pdf-view">
      <PdfToolbar
        label={t("toolbar.pdf")}
        start={tools.start}
        buttons={tools.buttons ?? []}
        extras={[
          ...(tools.extras ?? []),
          ...(bytes
            ? [
                {
                  id: "zoom",
                  fold: tools.fold?.zoom ?? 6,
                  node: <ZoomBar zoom={zoom} scale={scale} onZoom={setZoom} />,
                },
              ]
            : []),
        ]}
        status={tools.status}
        end={tools.end}
      />
      {tools.below}
      {bytes ? (
        <PdfPages
          bytes={bytes}
          zoom={zoom}
          onScale={setScale}
          onWheelZoom={wheel}
          memoryRef={memoryRef}
          {...sync}
        />
      ) : (
        empty
      )}
    </div>
  );
}

export function ZoomBar({
  zoom,
  scale,
  onZoom,
}: {
  zoom: Zoom;
  scale: number;
  onZoom: (zoom: Zoom) => void;
}) {
  const { t } = useTranslation();
  const percent = Math.round(scale * 100);
  const button = (label: string, icon: IconName, onClick: () => void, pressed?: boolean) => (
    <Tooltip content={label} side="bottom">
      <button type="button" className="ibtn zbtn" aria-label={label} aria-pressed={pressed} onClick={onClick}>
        <Icon name={icon} size={14} />
      </button>
    </Tooltip>
  );
  return (
    <div className="pdf-zoom" role="group" aria-label={t("compile.zoom", { percent })}>
      {button(t("compile.zoomOut"), "minus", () => onZoom(stepZoom(scale, -1)))}
      <Tooltip content={t("compile.wheelHint")} side="bottom">
        <span className="zoom-value">{percent}%</span>
      </Tooltip>
      {button(t("compile.zoomIn"), "plus", () => onZoom(stepZoom(scale, 1)))}
      {button(t("compile.fitWidth"), "fitWidth", () => onZoom("fit"), zoom === "fit")}
    </div>
  );
}

interface PagesProps extends SyncProps {
  bytes: Uint8Array;
  zoom: Zoom;
  /** The scale the pages are shown at (what "fit" comes to). */
  onScale?: (scale: number) => void;
  /** Ctrl (⌘) + wheel, or a pinch on a touchpad, over the pages: zoom by `factor`, keeping
   *  the point under the pointer where it is. (Dragging with the left button moves the pages.) */
  onWheelZoom?: (factor: number) => void;
  /** The user scrolled to another place. */
  onPlace?: (place: PdfPlace) => void;
  handleRef?: RefObject<PdfPagesHandle | null>;
  /** Starts at the place in here and keeps it up to date. */
  memoryRef: RefObject<PdfMemory>;
  /** A bookmark to go to, as picking it in the outline would. */
  jump?: PdfJump | null;
  /** No bookmark matches `jump`. */
  onJumpMissed?: () => void;
}

/** The pages of a PDF, one canvas each. A new `bytes` replaces the pages once it has
 *  loaded, so the old ones stay until then; the place on the page stays through that and
 *  through a change of zoom. */
export function PdfPages({
  bytes,
  zoom,
  onScale,
  onWheelZoom,
  onPlace,
  handleRef,
  memoryRef,
  target,
  onPick,
  pointRef,
  jump,
  onJumpMissed,
}: PagesProps) {
  const { t } = useTranslation();
  const [shown, setShown] = useState<{ pages: PdfPage[] } | null>(null);
  /** The links of each page and the outline, read after the pages are shown. */
  const [marks, setMarks] = useState<{ pages: PdfPage[]; links: PdfLink[][]; outline: PdfOutlineItem[] } | null>(
    null,
  );
  /** Where links and outline entries were followed from, last one last. */
  const [trail, setTrail] = useState<PdfPlace[]>([]);
  const [outlineOpen, setOutlineOpen] = useState(false);
  /** The pointer moved since the left button went down: the release ends a drag, not a click. */
  const dragged = useRef(false);
  const [error, setError] = useState<{ bytes: Uint8Array; message: string } | null>(null);
  const [width, setWidth] = useState(0);
  const box = useRef<HTMLDivElement>(null);
  const current = useRef<PdfDoc | null>(null);
  /** The place shown, before rounding to whole pixels. */
  const here = useRef<PdfPlace | null>(null);
  /** Where a scroll of our own ended; the event it causes is not the user's. */
  const quiet = useRef<number | null>(null);
  /** The point to keep under the pointer through the next zoom (Ctrl + wheel). */
  const anchor = useRef<PdfAnchor | null>(null);
  /** The scale shown, for the wheel listener. */
  const shownScale = useRef(1);

  useEffect(() => {
    let live = true;
    loadPdf(bytes).then(
      async (doc) => {
        const pages = await Promise.all(
          Array.from({ length: doc.pageCount }, (_, i) => doc.page(i + 1)),
        );
        if (!live) {
          doc.destroy();
          return;
        }
        const old = current.current;
        current.current = doc;
        setShown({ pages });
        old?.destroy();
        Promise.all([Promise.all(pages.map((p) => p.links())), doc.outline()]).then(
          ([links, outline]) => {
            if (live) setMarks({ pages, links, outline });
          },
          () => {},
        );
      },
      (e: unknown) => {
        if (live) setError({ bytes, message: String(e) });
      },
    );
    return () => {
      live = false;
    };
  }, [bytes]);

  useEffect(
    () => () => {
      current.current?.destroy();
      current.current = null;
    },
    [],
  );

  // Not React's onWheel: it cannot stop the pages from scrolling.
  const wheelZoom = useRef(onWheelZoom);
  useEffect(() => {
    wheelZoom.current = onWheelZoom;
  });
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    /** The pointer's last position while the left button is held down on the pages. */
    let drag: { x: number; y: number } | null = null;
    /** Where the left button went down. */
    let from = { x: 0, y: 0 };
    const down = (e: globalThis.MouseEvent) => {
      if (e.button !== 0) return;
      // A press on the box's own scroll bars scrolls as usual.
      const onBar =
        (el.offsetWidth > el.clientWidth && e.offsetX >= el.clientWidth) ||
        (el.offsetHeight > el.clientHeight && e.offsetY >= el.clientHeight);
      if (e.target === el && onBar) return;
      // No text selection or dragged picture: the pages move instead.
      e.preventDefault();
      drag = { x: e.clientX, y: e.clientY };
      from = drag;
      dragged.current = false;
      el.dataset.dragging = "true";
    };
    const move = (e: globalThis.MouseEvent) => {
      if (!drag) return;
      if ((e.buttons & 1) === 0) return up();
      if (Math.hypot(e.clientX - from.x, e.clientY - from.y) > CLICK_SLOP) dragged.current = true;
      el.scrollLeft -= e.clientX - drag.x;
      el.scrollTop -= e.clientY - drag.y;
      drag = { x: e.clientX, y: e.clientY };
    };
    const up = () => {
      drag = null;
      delete el.dataset.dragging;
    };
    /** Ctrl (⌘) held on the keyboard: a Ctrl + wheel event without it is a touchpad pinch. */
    let ctrlHeld = false;
    const key = (e: KeyboardEvent) => {
      ctrlHeld = e.ctrlKey || e.metaKey;
    };
    const blur = () => {
      ctrlHeld = false;
    };
    const wheel = (e: WheelEvent) => {
      if (!(e.ctrlKey || e.metaKey) || !wheelZoom.current) return;
      e.preventDefault();
      const factor = wheelFactor(e.deltaY, e.ctrlKey && !ctrlHeld);
      // At the end of the range nothing moves, so there is nothing to hold in place.
      if (zoomMoves(shownScale.current, factor)) {
        anchor.current = anchorAt(el, e.clientX, e.clientY);
      }
      wheelZoom.current(factor);
    };
    el.addEventListener("wheel", wheel, { passive: false });
    el.addEventListener("mousedown", down);
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
    window.addEventListener("keydown", key, true);
    window.addEventListener("keyup", key, true);
    window.addEventListener("blur", blur);
    return () => {
      el.removeEventListener("wheel", wheel);
      el.removeEventListener("mousedown", down);
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
      window.removeEventListener("keydown", key, true);
      window.removeEventListener("keyup", key, true);
      window.removeEventListener("blur", blur);
    };
  }, []);

  useEffect(() => {
    const el = box.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(() => setWidth(el.clientWidth));
    observer.observe(el);
    return () => observer.disconnect();
  }, []);

  const first = shown?.pages[0];
  const scale =
    zoom !== "fit" ? zoom : first && width > FIT_MARGIN ? (width - FIT_MARGIN) / first.width : 1;
  const failed = error?.bytes === bytes ? error.message : null;
  const pageCount = shown?.pages.length ?? 0;
  useEffect(() => {
    shownScale.current = scale;
  }, [scale]);

  useEffect(() => {
    if (shown) onScale?.(scale);
  }, [shown, scale, onScale]);

  const goTo = (place: PdfPlace) => {
    const el = box.current;
    if (!el) return;
    here.current = place;
    const before = el.scrollTop;
    scrollToPlace(el, place);
    if (el.scrollTop !== before) quiet.current = el.scrollTop;
  };

  // New pages or another zoom: back to the same place on the page; after a wheel zoom, the
  // point under the pointer stays there, and a linked PDF follows.
  useLayoutEffect(() => {
    const el = box.current;
    const held = anchor.current;
    anchor.current = null;
    if (el && shown && held) {
      scrollToAnchor(el, held);
      quiet.current = el.scrollTop;
      const place = placeOf(el);
      if (place) {
        here.current = place;
        memoryRef.current.place = place;
        onPlace?.(place);
      }
      return;
    }
    const place = here.current ?? memoryRef.current.place;
    if (shown && place) goTo(place);
    // onPlace is left out: only a new zoom or new pages move the view here.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [shown, scale, memoryRef]);

  useImperativeHandle(handleRef, () => ({ place: () => here.current ?? memoryRef.current.place, goTo }), [memoryRef]);

  const moved = () => {
    const el = box.current;
    if (!el) return;
    const ours = quiet.current !== null && Math.abs(el.scrollTop - quiet.current) < 2;
    quiet.current = null;
    if (ours) return;
    const place = placeOf(el);
    if (!place) return;
    here.current = place;
    memoryRef.current.place = place;
    onPlace?.(place);
  };

  // Scroll to a new SyncTeX place once its page is there.
  useEffect(() => {
    const el = box.current;
    if (!el || !target || target.seq === memoryRef.current.seq || target.spot.page > pageCount) return;
    const wrap = el.querySelector<HTMLElement>(`[data-page="${target.spot.page}"]`);
    if (!wrap) return;
    memoryRef.current.seq = target.seq;
    const top = wrap.offsetTop + (target.spot.v - target.spot.height) * scale;
    // Counted as the user's own scroll, so a linked PDF follows.
    el.scrollTop = Math.max(0, top - el.clientHeight / 3);
  }, [target, pageCount, scale, memoryRef]);

  useEffect(() => {
    if (!pointRef) return;
    pointRef.current = () => {
      const el = box.current;
      if (!el || !shown) return null;
      const probe = el.scrollTop + el.clientHeight / 3;
      const wraps = [...el.querySelectorAll<HTMLElement>("[data-page]")];
      const wrap = wraps.find((w) => w.offsetTop + w.offsetHeight > probe) ?? wraps[wraps.length - 1];
      if (!wrap) return null;
      const page = Number(wrap.dataset.page);
      return { page, x: (wrap.offsetWidth / 2) / scale, y: Math.max(0, probe - wrap.offsetTop) / scale };
    };
    return () => {
      pointRef.current = null;
    };
  }, [pointRef, shown, scale]);

  /** Follows a place in this PDF: remembered for "back", then scrolled to like the user's
   *  own scroll, so a linked PDF follows. */
  const goToDest = async (dest: PdfDest) => {
    const doc = current.current;
    const to = doc ? await doc.resolve(dest) : null;
    const el = box.current;
    const wrap = to && el?.querySelector<HTMLElement>(`[data-page="${to.page}"]`);
    if (!el || !to || !wrap) return;
    const at = placeOf(el);
    if (at) setTrail((t) => [...t.slice(1 - TRAIL_LENGTH), at]);
    el.scrollTop = Math.max(0, wrap.offsetTop + (to.top ?? 0) * scale - JUMP_MARGIN);
  };

  const follow = (target: { url?: string | null; dest?: PdfDest | null }) => {
    if (target.url) openLink(target.url).catch(() => {});
    else if (target.dest) void goToDest(target.dest);
  };

  const back = () => {
    const el = box.current;
    const last = trail.at(-1);
    if (!el || !last) return;
    setTrail((t) => t.slice(0, -1));
    scrollToPlace(el, last);
  };

  const clickLink = (link: PdfLink) => (e: MouseEvent<HTMLElement>) => {
    e.preventDefault();
    if (dragged.current) return;
    follow(link);
  };

  // A jump waits for the outline of the pages shown.
  useEffect(() => {
    if (!jump || jump.seq === memoryRef.current.jumpSeq || !marks || marks.pages !== shown?.pages) return;
    memoryRef.current.jumpSeq = jump.seq;
    const item = firstBookmark(marks.outline, [jump, ...(jump.also ?? [])]);
    if (item?.dest) follow(item);
    else onJumpMissed?.();
    // `follow` and `onJumpMissed` are new on every render: only a new jump or outline counts.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [jump, marks, shown, memoryRef]);

  const links = marks && marks.pages === shown?.pages ? marks.links : null;
  const outline = marks && marks.pages === shown?.pages ? marks.outline : [];

  const pick = (page: number) => (e: MouseEvent<HTMLDivElement>) => {
    if (!onPick) return;
    const rect = e.currentTarget.getBoundingClientRect();
    onPick({ page, x: (e.clientX - rect.left) / scale, y: (e.clientY - rect.top) / scale });
  };

  return (
    <div className="pdf-frame">
      <div className="pdf-pages" ref={box} onScroll={moved}>
        {failed && (
          <p className="notice" role="alert">
            {t("compile.pdfFailed", { message: failed })}
          </p>
        )}
        {shown?.pages.map((page, i) => (
          <div key={i} className="pdf-page-wrap" data-page={i + 1} onDoubleClick={pick(i + 1)}>
            <PageCanvas page={page} scale={scale} n={i + 1} />
            {links?.[i]?.map((link, k) => (
              <a
                key={k}
                className="pdf-link"
                href={link.url ?? "#"}
                title={link.url ?? undefined}
                aria-label={link.url ?? t("compile.linkTo")}
                draggable={false}
                onClick={clickLink(link)}
                onDoubleClick={(e) => e.stopPropagation()}
                style={{
                  left: `${link.x * scale}px`,
                  top: `${link.y * scale}px`,
                  width: `${link.width * scale}px`,
                  height: `${link.height * scale}px`,
                }}
              />
            ))}
            {target && target.spot.page === i + 1 && (
              <SyncMark key={target.seq} spot={target.spot} scale={scale} pageWidth={page.width} />
            )}
          </div>
        ))}
      </div>
      {(trail.length > 0 || outline.length > 0) && (
        <div className="pdf-float">
          {trail.length > 0 && (
            <Tooltip content={t("compile.linkBack")} side="bottom">
              <button type="button" className="ibtn" aria-label={t("compile.linkBack")} onClick={back}>
                <Icon name="back" size={14} />
              </button>
            </Tooltip>
          )}
          {outline.length > 0 && (
            <Tooltip content={t("compile.outline")} side="bottom">
              <button
                type="button"
                className="ibtn"
                aria-label={t("compile.outline")}
                aria-expanded={outlineOpen}
                onClick={() => setOutlineOpen((o) => !o)}
              >
                <Icon name="contents" size={14} />
              </button>
            </Tooltip>
          )}
        </div>
      )}
      {outlineOpen && outline.length > 0 && (
        <nav
          className="pdf-outline"
          aria-label={t("compile.outline")}
          onKeyDown={(e) => {
            if (e.key === "Escape") setOutlineOpen(false);
          }}
        >
          <OutlineList
            items={outline}
            onPick={(item) => {
              setOutlineOpen(false);
              follow(item);
            }}
          />
        </nav>
      )}
    </div>
  );
}

/** The outline's entries, each under the one it belongs to. */
function OutlineList({
  items,
  onPick,
}: {
  items: PdfOutlineItem[];
  onPick: (item: PdfOutlineItem) => void;
}) {
  return (
    <ul>
      {items.map((item, k) => (
        <li key={k}>
          <button type="button" disabled={!item.dest && !item.url} onClick={() => onPick(item)}>
            {item.title}
          </button>
          {item.items.length > 0 && <OutlineList items={item.items} onPick={onPick} />}
        </li>
      ))}
    </ul>
  );
}

/** One page, drawn only while it is within a screen of the visible part: two long papers
 *  side by side would otherwise hold every page's pixels at once. */
/** The window's pixel ratio, kept up to date: it changes with the interface zoom and when the
 *  window moves to a screen of another scaling. */
export function useDevicePixelRatio(): number {
  const [ratio, setRatio] = useState(() => window.devicePixelRatio || 1);
  useEffect(() => {
    if (typeof window.matchMedia !== "function") return;
    // A query for the ratio now: it stops matching when the ratio changes; then ask again.
    const query = window.matchMedia(`(resolution: ${ratio}dppx)`);
    const onChange = () => setRatio(window.devicePixelRatio || 1);
    query.addEventListener("change", onChange);
    return () => query.removeEventListener("change", onChange);
  }, [ratio]);
  return ratio;
}

function PageCanvas({ page, scale, n }: { page: PdfPage; scale: number; n: number }) {
  const { t } = useTranslation();
  const ratio = useDevicePixelRatio();
  const canvas = useRef<HTMLCanvasElement>(null);
  const [near, setNear] = useState(typeof IntersectionObserver === "undefined");
  useEffect(() => {
    const el = canvas.current;
    if (!el || typeof IntersectionObserver === "undefined") return;
    const observer = new IntersectionObserver(
      (entries) => setNear(entries.at(-1)?.isIntersecting ?? false),
      { root: el.closest(".pdf-pages"), rootMargin: "100% 0px" },
    );
    observer.observe(el);
    return () => observer.disconnect();
  }, []);
  /** What the canvas holds a finished drawing of. */
  const drawn = useRef<{ page: PdfPage; ratio: number } | null>(null);
  useEffect(() => {
    const el = canvas.current;
    if (!el) return;
    if (!near) {
      el.width = 0;
      drawn.current = null;
      return;
    }
    let run: { cancel: () => void } | null = null;
    let stopped = false;
    const draw = () => {
      const now = page.render(el, scale);
      run = now;
      now.done.then(
        () => {
          if (!stopped) drawn.current = { page, ratio };
        },
        () => {},
      );
    };
    // Only the zoom changed: the drawing there is stretched to the new size at once, and drawn
    // again once the zoom stops changing, as a pinch or the wheel sends many steps.
    const zoomOnly = drawn.current?.page === page && drawn.current.ratio === ratio;
    const timer = zoomOnly ? setTimeout(draw, REDRAW_AFTER_MS) : null;
    if (!zoomOnly) draw();
    return () => {
      stopped = true;
      if (timer !== null) clearTimeout(timer);
      run?.cancel();
    };
    // `ratio`: pdf.js reads the pixel ratio when it draws; a new one needs a new drawing.
  }, [page, scale, near, ratio]);
  return (
    <canvas
      ref={canvas}
      className="pdf-page"
      role="img"
      aria-label={t("compile.page", { n })}
      style={{ width: `${page.width * scale}px`, height: `${page.height * scale}px` }}
    />
  );
}

/** The outline around a SyncTeX place: its box, or a full-width band when it has none. */
function SyncMark({ spot, scale, pageWidth }: { spot: PdfSpot; scale: number; pageWidth: number }) {
  const height = Math.max(spot.height, 8);
  const boxless = spot.width <= 0;
  return (
    <span
      className="sync-mark"
      aria-hidden
      style={{
        left: `${(boxless ? 0 : spot.h) * scale}px`,
        top: `${(spot.v - height) * scale}px`,
        width: `${(boxless ? pageWidth : spot.width) * scale}px`,
        height: `${(height + 3) * scale}px`,
      }}
    />
  );
}
