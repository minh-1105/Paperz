import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import type { UpdateProgress } from "../api/generated";
import { UpdateNotice } from "./UpdateNotice";
import { UpdateSection } from "./UpdateSection";
import { UPDATE_KEY, useUpdate, type UpdateApi } from "./useUpdate";

const NEW = { version: "0.1.2", notes: "Chữ trong hình" };

function fake(over: Partial<UpdateApi> = {}): UpdateApi {
  return {
    version: () => Promise.resolve("0.1.1"),
    check: vi.fn(() => Promise.resolve(NEW)),
    download: vi.fn(() => Promise.resolve()),
    install: vi.fn(() => new Promise<void>(() => {})),
    ...over,
  };
}

function App({
  api,
  busy = false,
  save = () => Promise.resolve(true),
}: {
  api: UpdateApi;
  busy?: boolean;
  save?: () => Promise<boolean>;
}) {
  const updates = useUpdate(api, busy, save);
  return (
    <>
      <UpdateNotice updates={updates} />
      <UpdateSection updates={updates} api={api} />
    </>
  );
}

const button = (name: string) => screen.findByRole("button", { name });

describe("updates", () => {
  beforeEach(() => localStorage.clear());

  it("checks at start, at most once a day, and shows the notes", async () => {
    const api = fake();
    const { unmount } = render(<App api={api} />);
    expect(await button("Cập nhật")).toBeTruthy();
    expect(screen.getByText("Chữ trong hình")).toBeTruthy();
    expect(screen.getByText("Phiên bản 0.1.1")).toBeTruthy();
    unmount();
    render(<App api={api} />);
    await act(() => Promise.resolve());
    expect(api.check).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("button", { name: "Cập nhật" })).toBeNull();
  });

  it("does not check by itself when that is off, only when asked", async () => {
    const api = fake({ check: vi.fn(() => Promise.resolve(null)) });
    localStorage.setItem(UPDATE_KEY, JSON.stringify({ auto: false, last: 0 }));
    render(<App api={api} />);
    await act(() => Promise.resolve());
    expect(api.check).not.toHaveBeenCalled();
    fireEvent.click(await button("Tìm bản cập nhật"));
    expect(await screen.findByText("Đang dùng bản mới nhất.")).toBeTruthy();
    fireEvent.click(screen.getByRole("checkbox"));
    expect(JSON.parse(localStorage.getItem(UPDATE_KEY) ?? "{}")).toMatchObject({ auto: true });
  });

  it("stays quiet when the daily check fails, but not a check asked for", async () => {
    const api = fake({ check: vi.fn(() => Promise.reject(new Error("offline"))) });
    render(<App api={api} />);
    await act(() => Promise.resolve());
    expect(screen.queryByRole("alert")).toBeNull();
    fireEvent.click(await button("Tìm bản cập nhật"));
    expect((await screen.findByRole("alert")).textContent).toContain("offline");
  });

  it("downloads, saves what is open, then installs", async () => {
    let finish = () => {};
    let progress: (p: UpdateProgress) => void = () => {};
    const api = fake({
      download: vi.fn((onProgress) => {
        progress = onProgress;
        return new Promise<void>((resolve) => (finish = resolve));
      }),
    });
    const save = vi.fn(() => Promise.resolve(true));
    render(<App api={api} save={save} />);
    fireEvent.click(await button("Cập nhật"));
    act(() => progress({ done: 32_000_000, total: 64_000_000 }));
    expect(screen.getByText("32 / 64 MB")).toBeTruthy();
    expect(save).not.toHaveBeenCalled();
    finish();
    await screen.findByText(/Đang cài PaperZ 0.1.2/);
    expect(save).toHaveBeenCalledTimes(1);
    expect(api.install).toHaveBeenCalledTimes(1);
  });

  it("waits for the user when something is running, or a file was not saved", async () => {
    const api = fake();
    render(<App api={api} busy save={() => Promise.resolve(false)} />);
    fireEvent.click(await button("Cập nhật"));
    const restart = await button("Khởi động lại để cập nhật");
    expect(api.install).not.toHaveBeenCalled();
    fireEvent.click(restart);
    expect(await screen.findByText(/Chưa lưu được tệp đang mở/)).toBeTruthy();
    expect(api.install).not.toHaveBeenCalled();
  });

  it("offers the update again after a failed download, and can be put off", async () => {
    const api = fake({ download: () => Promise.reject(new Error("signature mismatch")) });
    render(<App api={api} />);
    fireEvent.click(await button("Cập nhật"));
    const bar = screen.getByRole("region", { name: "Cập nhật" });
    expect((await within(bar).findByRole("alert")).textContent).toContain("signature mismatch");
    fireEvent.click(await button("Để sau"));
    expect(screen.queryByRole("button", { name: "Cập nhật" })).toBeNull();
  });
});
