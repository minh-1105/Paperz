import { fireEvent, render, screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import "../i18n";
import type { FolderScan, TexCandidate } from "../api/generated";
import { OpenFolder } from "./OpenFolder";

const candidate = (path: string, has_pdf = false): TexCandidate => ({ path, has_pdf });

const pair: FolderScan = {
  folder: "D:\\paper",
  name: "paper",
  candidates: [candidate("EN/a_en.tex", true), candidate("VI/a_vi.tex")],
  original: 0,
  translation: 1,
};

const three: FolderScan = {
  folder: "D:\\paper",
  name: "paper",
  candidates: [candidate("a.tex"), candidate("b.tex"), candidate("c.tex")],
};

function setup(scan: FolderScan, onOpen = vi.fn(() => Promise.resolve())) {
  const onCancel = vi.fn();
  render(<OpenFolder scan={scan} onOpen={onOpen} onCancel={onCancel} />);
  const picker = (name: string) => screen.getByRole("combobox", { name }) as HTMLSelectElement;
  return {
    onOpen,
    onCancel,
    original: () => picker("Bản gốc"),
    translation: () => picker("Bản dịch"),
    open: () => screen.getByRole("button", { name: "Mở" }) as HTMLButtonElement,
  };
}

const choose = (select: HTMLSelectElement, value: string) =>
  fireEvent.change(select, { target: { value } });

describe("OpenFolder", () => {
  it("shows the guessed pair, swaps it and opens it", () => {
    const view = setup(pair);
    expect(view.original().value).toBe("EN/a_en.tex");
    expect(view.translation().value).toBe("VI/a_vi.tex");
    fireEvent.click(screen.getByRole("button", { name: "Đổi chỗ" }));
    expect(view.original().value).toBe("VI/a_vi.tex");
    expect(view.translation().value).toBe("EN/a_en.tex");
    fireEvent.click(screen.getByRole("button", { name: "Đổi chỗ" }));
    fireEvent.click(view.open());
    expect(view.onOpen).toHaveBeenCalledWith({
      translation: "VI/a_vi.tex",
      original: "EN/a_en.tex",
      use_existing_pdf: true,
    });
  });

  it("marks the files that have a PDF", () => {
    const view = setup(pair);
    const options = within(view.original()).getAllByRole("option");
    expect(options.map((o) => o.textContent)).toEqual([
      "Chọn…",
      "EN/a_en.tex · có PDF",
      "VI/a_vi.tex",
    ]);
  });

  it("asks for both when nothing was guessed, and they must differ", () => {
    const view = setup({ ...three, original: null, translation: null });
    expect(view.original().value).toBe("");
    expect(view.translation().value).toBe("");
    expect(view.open().disabled).toBe(true);
    choose(view.original(), "a.tex");
    expect(view.open().disabled).toBe(true);
    choose(view.translation(), "a.tex");
    expect(view.open().disabled).toBe(true);
    choose(view.translation(), "b.tex");
    expect(view.open().disabled).toBe(false);
  });

  it("leaves the PDF question out when no file has one", () => {
    const view = setup(three);
    choose(view.original(), "a.tex");
    choose(view.translation(), "b.tex");
    expect(screen.queryByRole("checkbox")).toBeNull();
    fireEvent.click(view.open());
    expect(view.onOpen).toHaveBeenCalledWith({
      translation: "b.tex",
      original: "a.tex",
      use_existing_pdf: false,
    });
  });

  it("sends the PDF choice when it is turned off", () => {
    const view = setup(pair);
    const box = screen.getByRole("checkbox", { name: "Dùng PDF có sẵn" }) as HTMLInputElement;
    expect(box.checked).toBe(true);
    fireEvent.click(box);
    fireEvent.click(view.open());
    expect(view.onOpen).toHaveBeenCalledWith(
      expect.objectContaining({ use_existing_pdf: false }),
    );
  });

  it("opens once while pending, and says why it could not", async () => {
    let fail: (reason: string) => void = () => {};
    const onOpen = vi.fn(
      () =>
        new Promise<void>((_resolve, reject) => {
          fail = reject;
        }),
    );
    const view = setup(pair, onOpen);
    fireEvent.click(view.open());
    expect(view.open().disabled).toBe(true);
    fireEvent.click(view.open());
    expect(onOpen).toHaveBeenCalledTimes(1);
    fail("not_found");
    expect((await screen.findByRole("alert")).textContent).toContain("Không tìm thấy");
    expect(view.open().disabled).toBe(false);
  });

  it("cancels", () => {
    const view = setup(pair);
    fireEvent.click(screen.getByRole("button", { name: "Huỷ" }));
    expect(view.onCancel).toHaveBeenCalled();
  });
});
