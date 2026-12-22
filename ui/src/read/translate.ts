import type { TranslateEvent } from "../api/generated";

/** One running (or just ended) translation of a section. */
export interface TranslateProgress {
  docId: string;
  sectionId: string;
  /** Translatable units in the section; 0 until the first event. */
  total: number;
  done: number;
  /** Units finished so far (heading id `<section>.h`, then block ids). */
  finished: string[];
  /** Units for which no usable translation came back. */
  failed: number;
  running: boolean;
  /** The user stopped it. */
  stopped: boolean;
  /** Why the run stopped early, as the command reported it. */
  error?: string;
  /** When the wait the provider asked for (a rate limit) ends, in `Date.now()` time. */
  waitUntil?: number;
}

export function startProgress(docId: string, sectionId: string): TranslateProgress {
  return { docId, sectionId, total: 0, done: 0, finished: [], failed: 0, running: true, stopped: false };
}

/** `p` without its wait: a unit moved, so the request went through. */
function moved(p: TranslateProgress): TranslateProgress {
  const rest = { ...p };
  delete rest.waitUntil;
  return rest;
}

export function applyEvent(
  p: TranslateProgress,
  e: TranslateEvent,
  now: number = Date.now(),
): TranslateProgress {
  switch (e.event) {
    case "section_started":
      return { ...p, total: e.total };
    case "waiting":
      return { ...p, waitUntil: now + e.millis };
    case "block_started":
      return moved(p);
    case "block_finished":
      return {
        ...moved(p),
        done: p.done + 1,
        finished: [...p.finished, e.report.block_id],
        failed: p.failed + (e.report.result.result === "failed" ? 1 : 0),
      };
  }
}

/** A run over every section of a paper that still has units to translate. How far it is comes
 *  from the paper's own counts, so only what those do not say is kept here. */
export interface PaperRun {
  docId: string;
  running: boolean;
  /** Units for which no usable translation came back. */
  failed: number;
  stopped: boolean;
  /** Why the run stopped early, as the command reported it. */
  error?: string;
}

export function finishProgress(
  p: TranslateProgress,
  error?: string,
  stopped = false,
): TranslateProgress {
  const ended: TranslateProgress = { ...p, running: false, stopped };
  if (error !== undefined) ended.error = error;
  return ended;
}
