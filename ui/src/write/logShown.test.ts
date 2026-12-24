import { act, renderHook } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import type { ProjectCompile } from "../api/generated";
import { LOG_KEY, loadLogShown, saveLogShown, useLogShown } from "./logShown";

const result = (errors: number): ProjectCompile => ({
  status: errors > 0 ? "failed" : "success",
  millis: 1000,
  preview: true,
  log: "log",
  messages: Array.from({ length: errors }, () => ({
    severity: "error" as const,
    file: "main.tex",
    line: 1,
    message: "x",
  })),
});

describe("the compile log's shown state", () => {
  beforeEach(() => localStorage.clear());

  it("is shown unless the user hid it", () => {
    expect(loadLogShown()).toBe(true);
    saveLogShown(false);
    expect(localStorage.getItem(LOG_KEY)).toBe("0");
    expect(loadLogShown()).toBe(false);
    saveLogShown(true);
    expect(loadLogShown()).toBe(true);
  });

  it("opens for errors without forgetting that it was hidden, and follows the choice after", () => {
    saveLogShown(false);
    const { result: log, rerender } = renderHook(({ r }) => useLogShown(r), {
      initialProps: { r: null as ProjectCompile | null },
    });
    expect(log.current.shown).toBe(false);

    rerender({ r: result(1) });
    expect(log.current.shown).toBe(true);
    expect(localStorage.getItem(LOG_KEY)).toBe("0");

    act(() => log.current.toggle());
    expect(log.current.shown).toBe(false);
    expect(localStorage.getItem(LOG_KEY)).toBe("0");

    rerender({ r: result(0) });
    expect(log.current.shown).toBe(false);

    rerender({ r: result(2) });
    expect(log.current.shown).toBe(true);
  });

  it("opens for a failed or timed-out run that gave no error message", () => {
    saveLogShown(false);
    const { result: log, rerender } = renderHook(({ r }) => useLogShown(r), {
      initialProps: { r: null as ProjectCompile | null },
    });
    rerender({ r: { ...result(0), status: "failed" } });
    expect(log.current.shown).toBe(true);
    rerender({ r: { ...result(0), status: "timed_out" } });
    expect(log.current.shown).toBe(true);
    expect(localStorage.getItem(LOG_KEY)).toBe("0");
  });

  it("remembers showing it again", () => {
    saveLogShown(false);
    const { result: log, rerender } = renderHook(({ r }) => useLogShown(r), {
      initialProps: { r: result(0) as ProjectCompile | null },
    });
    act(() => log.current.toggle());
    expect(log.current.shown).toBe(true);
    expect(localStorage.getItem(LOG_KEY)).toBe("1");
    rerender({ r: result(0) });
    expect(log.current.shown).toBe(true);
  });
});
