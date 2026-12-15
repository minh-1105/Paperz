import { act, renderHook } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { ProjectCompile } from "../api/generated";
import { AUTO_COMPILE_MS, useAutoCompile, useCompile, type CompileApi } from "./useCompile";

const ok: ProjectCompile = { status: "success", messages: [], log: "", millis: 10, preview: true };
const failed: ProjectCompile = { ...ok, status: "failed" };

function deferred<T>() {
  let resolve!: (v: T) => void;
  let reject!: (e: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

const flush = () => act(() => Promise.resolve());

describe("useCompile", () => {
  it("saves, compiles and bumps the preview on success only", async () => {
    const api: CompileApi = { compile: vi.fn().mockResolvedValueOnce(ok).mockResolvedValueOnce(failed) };
    const save = vi.fn().mockResolvedValue(true);
    const { result } = renderHook(() => useCompile(api, "p", save));
    expect(result.current.run.status).toBe("idle");
    act(() => result.current.compile());
    expect(result.current.run.status).toBe("running");
    await flush();
    await flush();
    expect(save).toHaveBeenCalledTimes(1);
    expect(result.current.run).toEqual({ status: "done", result: ok });
    expect(result.current.previewVersion).toBe(1);
    act(() => result.current.compile());
    expect(result.current.run).toEqual({ status: "running", last: ok });
    await flush();
    await flush();
    expect(result.current.run).toEqual({ status: "done", result: failed });
    expect(result.current.previewVersion).toBe(1);
  });

  it("does not compile when the save failed", async () => {
    const api: CompileApi = { compile: vi.fn() };
    const { result } = renderHook(() => useCompile(api, "p", () => Promise.resolve(false)));
    act(() => result.current.compile());
    await flush();
    expect(api.compile).not.toHaveBeenCalled();
    expect(result.current.run).toEqual({ status: "error", code: "not_saved" });
  });

  it("keeps only the newest compile's answer", async () => {
    const first = deferred<ProjectCompile>();
    const second = deferred<ProjectCompile>();
    const api: CompileApi = {
      compile: vi.fn().mockReturnValueOnce(first.promise).mockReturnValueOnce(second.promise),
    };
    const { result } = renderHook(() => useCompile(api, "p", () => Promise.resolve(true)));
    act(() => result.current.compile());
    await flush();
    act(() => result.current.compile());
    await flush();
    await act(async () => second.resolve(failed));
    await act(async () => first.reject("cancelled"));
    expect(result.current.run).toEqual({ status: "done", result: failed });
  });

  it("reports errors with their code and resets for another project", async () => {
    const api: CompileApi = { compile: vi.fn().mockRejectedValue("no_tex") };
    const { result, rerender } = renderHook(({ id }) => useCompile(api, id, () => Promise.resolve(true)), {
      initialProps: { id: "p" },
    });
    act(() => result.current.compile());
    await flush();
    await flush();
    expect(result.current.run).toEqual({ status: "error", code: "no_tex" });
    rerender({ id: "q" });
    expect(result.current.run.status).toBe("idle");
  });
});

describe("useAutoCompile", () => {
  afterEach(() => vi.useRealTimers());

  it("compiles once typing stops, only when on and the file has edits", () => {
    vi.useFakeTimers();
    const compile = vi.fn();
    const { rerender } = renderHook(
      ({ on, text, dirty }) => useAutoCompile(on, text, dirty, compile),
      { initialProps: { on: true, text: "a", dirty: false } },
    );
    vi.advanceTimersByTime(AUTO_COMPILE_MS * 2);
    expect(compile).not.toHaveBeenCalled();
    rerender({ on: true, text: "ab", dirty: true });
    vi.advanceTimersByTime(AUTO_COMPILE_MS - 100);
    rerender({ on: true, text: "abc", dirty: true });
    vi.advanceTimersByTime(AUTO_COMPILE_MS - 100);
    expect(compile).not.toHaveBeenCalled();
    vi.advanceTimersByTime(200);
    expect(compile).toHaveBeenCalledTimes(1);
    rerender({ on: false, text: "abcd", dirty: true });
    vi.advanceTimersByTime(AUTO_COMPILE_MS * 2);
    expect(compile).toHaveBeenCalledTimes(1);
  });
});
