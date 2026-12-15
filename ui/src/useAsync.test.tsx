import { act, renderHook, waitFor } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { useAsync } from "./useAsync";

describe("useAsync", () => {
  it("keeps the last answer while reloading the same key", async () => {
    let answer = 1;
    let release: () => void = () => {};
    const load = () =>
      answer === 1
        ? Promise.resolve(answer)
        : new Promise<number>((resolve) => {
            release = () => resolve(answer);
          });
    const { result } = renderHook(() => useAsync(load, "k"));
    await waitFor(() => expect(result.current[0]).toEqual({ status: "done", value: 1 }));
    answer = 2;
    act(() => result.current[1]());
    expect(result.current[0]).toEqual({ status: "done", value: 1 });
    await act(async () => release());
    expect(result.current[0]).toEqual({ status: "done", value: 2 });
  });

  it("is loading again when the key changes", async () => {
    const { result, rerender } = renderHook(({ k }) => useAsync(() => Promise.resolve(k), k), {
      initialProps: { k: "a" },
    });
    await waitFor(() => expect(result.current[0]).toEqual({ status: "done", value: "a" }));
    rerender({ k: "b" });
    expect(result.current[0]).toEqual({ status: "loading" });
  });
});
