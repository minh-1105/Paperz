import { describe, expect, it } from "vitest";
import type { TranslateEvent } from "../api/generated";
import { applyEvent, finishProgress, startPaperRun, startProgress, unitDone } from "./translate";

const finished = (index: number, block_id: string, failed = false): TranslateEvent => ({
  event: "block_finished",
  index,
  report: {
    block_id,
    result: failed
      ? { result: "failed", problems: ["x"] }
      : { result: "translated", status: "ok", from_cache: false, attempts: 1, issues: [] },
  },
});

describe("paper run estimate", () => {
  it("says how long the rest takes at the pace so far, once there is a pace", () => {
    let run = startPaperRun("d", 10, 0);
    run = unitDone(run, false, 20_000);
    run = unitDone(run, true, 40_000);
    expect(run.failed).toBe(1);
    expect(run.leftMs).toBeUndefined();
    run = unitDone(run, false, 60_000);
    // 3 units in 60 s, 7 to go.
    expect(run.leftMs).toBe(140_000);
    for (let i = 0; i < 7; i += 1) run = unitDone(run, false, 70_000 + i);
    expect(run.leftMs).toBe(0);
  });
});

describe("translate progress", () => {
  it("starts running with nothing known", () => {
    expect(startProgress("d", "s1")).toEqual({
      docId: "d",
      sectionId: "s1",
      total: 0,
      done: 0,
      finished: [],
      failed: 0,
      running: true,
      stopped: false,
    });
  });

  it("counts finished units and failures", () => {
    let p = startProgress("d", "s1");
    p = applyEvent(p, { event: "section_started", total: 3 });
    p = applyEvent(p, { event: "block_started", index: 0, block_id: "s1.h" });
    p = applyEvent(p, finished(0, "s1.h"));
    p = applyEvent(p, finished(1, "s1.b1", true));
    expect(p.total).toBe(3);
    expect(p.done).toBe(2);
    expect(p.finished).toEqual(["s1.h", "s1.b1"]);
    expect(p.failed).toBe(1);
    expect(p.running).toBe(true);
  });

  it("keeps when a wait the provider asked for ends, until the next unit moves", () => {
    let p = startProgress("d", "s1");
    p = applyEvent(p, { event: "waiting", millis: 43_000 }, 1_000);
    expect(p.waitUntil).toBe(44_000);
    p = applyEvent(p, finished(0, "s1.h"), 50_000);
    expect(p.waitUntil).toBeUndefined();
    p = applyEvent(p, { event: "waiting", millis: 2_000 }, 60_000);
    p = applyEvent(p, { event: "block_started", index: 1, block_id: "s1.b1" }, 70_000);
    expect(p.waitUntil).toBeUndefined();
  });

  it("stops, keeping an error", () => {
    const p = finishProgress(startProgress("d", "s1"), "boom");
    expect(p.running).toBe(false);
    expect(p.error).toBe("boom");
    expect(finishProgress(startProgress("d", "s1")).error).toBeUndefined();
  });

  it("ends as stopped without an error", () => {
    const p = finishProgress(startProgress("d", "s1"), undefined, true);
    expect(p.running).toBe(false);
    expect(p.stopped).toBe(true);
    expect(p.error).toBeUndefined();
  });
});
