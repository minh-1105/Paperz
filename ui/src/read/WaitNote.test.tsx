import { act, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import { WaitNote } from "./WaitNote";

describe("WaitNote", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.setSystemTime(10_000);
  });
  afterEach(() => vi.useRealTimers());

  it("counts the wait down and goes away when it is over", () => {
    render(<WaitNote until={13_000} />);
    expect(screen.getByRole("status").textContent).toContain("3");
    act(() => vi.advanceTimersByTime(1_000));
    expect(screen.getByRole("status").textContent).toContain("2");
    act(() => vi.advanceTimersByTime(2_000));
    expect(screen.queryByRole("status")).toBeNull();
  });

  it("shows nothing for a wait already over", () => {
    render(<WaitNote until={9_000} />);
    expect(screen.queryByRole("status")).toBeNull();
  });
});
