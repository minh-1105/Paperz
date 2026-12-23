import { fireEvent, render, screen, within } from "@testing-library/react";
import type { ComponentProps } from "react";
import { describe, expect, it, vi } from "vitest";
import "../i18n";
import type { LabelView, SectionView } from "../api/generated";
import { Reader } from "../Reader";
import { startEdit } from "./editing";

const labelView = (n: number, rest: Partial<LabelView> = {}): LabelView => ({
  id: `s1.b1.l${n}`,
  checks: [],
  ...rest,
});
const machine = (text: string) => ({ origin: "machine" as const, status: "ok" as const, text });

const view: SectionView = {
  doc_id: "d",
  section_id: "s1",
  heading: "",
  heading_checks: [],
  level: 1,
  blocks: [
    {
      block: {
        type: "figure",
        id: "s1.b1",
        caption: "Training loss.",
        labels: [
          { id: "s1.b1.l1", text: "Epoch", kind: "vector" },
          { id: "s1.b1.l2", text: "Our method", kind: "vector" },
          { id: "s1.b1.l3", text: "Adam", kind: "vector" },
          { id: "s1.b1.l4", text: "Baseline", kind: "vector" },
        ],
      },
      checks: [],
      translation: machine("Mất mát khi huấn luyện."),
      labels: [
        labelView(1, { translation: machine("Số vòng"), placement: "figure" }),
        labelView(2, {
          translation: machine("Phương pháp của chúng tôi"),
          placement: "key",
          checks: [{ kind: "colloquial", word: "ạ" }],
        }),
        labelView(3, {
          translation: { origin: "human", status: "ok", text: "Adam" },
          placement: "kept",
        }),
        labelView(4),
      ],
    },
  ],
  placeholders: {},
  placeholder_text: {},
};

function show(props: Partial<ComponentProps<typeof Reader>> = {}) {
  return render(
    <Reader
      view={view}
      translationSide="right"
      layout="both"
      split={50}
      onSplit={() => {}}
      onSwap={() => {}}
      {...props}
    />,
  );
}

const items = () =>
  within(screen.getByRole("region", { name: "Chữ trong hình" }))
    .getAllByRole("listitem")
    .filter((li) => li.dataset.block);
const item = (index: number): HTMLElement => {
  const li = items()[index];
  if (!li) throw new Error(`no label ${index}`);
  return li;
};

describe("the words of a table", () => {
  const table: SectionView = {
    ...view,
    blocks: [
      {
        block: {
          type: "table",
          id: "s1.b1",
          markdown: "| Model |",
          labels: [
            { id: "s1.b1.l1", text: "Model", kind: "vector" },
            { id: "s1.b1.l2", text: "Size", kind: "vector" },
          ],
        },
        checks: [],
        labels: [
          labelView(1, { translation: machine("Mô hình"), placement: "figure" }),
          labelView(2, { translation: machine("Kích thước"), placement: "kept" }),
        ],
      },
    ],
  };
  const cells = () =>
    within(screen.getByRole("region", { name: "Chữ trong bảng" }))
      .getAllByRole("listitem")
      .filter((li) => li.dataset.block);

  it("are listed, and stay in their cells whatever the choice for figures", () => {
    show({ view: table, labelMode: "key_only" });
    const [model, size] = cells();
    expect(model?.textContent).toContain("Mô hình");
    expect(model?.textContent).toContain("trong bảng");
    expect(size?.textContent).toContain("giữ nguyên");
  });

  it("can be edited", () => {
    show({ view: table, editing: startEdit(table, "s1.b1.l1") ?? undefined });
    expect(screen.getByRole("button", { name: "Lưu" })).toBeTruthy();
  });
});

describe("the words of a figure", () => {
  it("lists each with its translation, where it goes, and its checks", () => {
    show();
    const [epoch, method, adam, baseline] = [item(0), item(1), item(2), item(3)];
    expect(epoch.textContent).toContain("Số vòng");
    expect(within(epoch).getByText("trong hình")).toBeTruthy();
    expect(within(method).getByText("ở chú giải")).toBeTruthy();
    expect(method.textContent).toContain("«ạ»");
    // Kept words are shown once.
    expect(within(adam).getAllByText("Adam")).toHaveLength(1);
    expect(within(adam).getByText("giữ nguyên")).toBeTruthy();
    expect(within(baseline).getByText("Chưa dịch")).toBeTruthy();
  });

  it("follows the paper's choice for its translated PDF", () => {
    const shown = show({ labelMode: "key_only" });
    expect(within(item(0)).getByText("ở chú giải")).toBeTruthy();
    expect(within(item(2)).getByText("giữ nguyên")).toBeTruthy();
    shown.unmount();
    show({ labelMode: "keep" });
    expect(within(item(0)).getByText("giữ nguyên")).toBeTruthy();
  });

  it("switches between keeping and translating", () => {
    const onKeepLabel = vi.fn();
    show({ onKeepLabel, labelError: { labelId: "s1.b1.l1", message: "disk full" } });
    fireEvent.click(within(item(0)).getByRole("button", { name: "Giữ nguyên" }));
    fireEvent.click(within(item(2)).getByRole("button", { name: "Dịch" }));
    expect(onKeepLabel.mock.calls).toEqual([
      ["s1.b1.l1", true],
      ["s1.b1.l3", false],
    ]);
    expect(within(item(0)).getByRole("alert").textContent).toContain("disk full");
  });

  it("edits a label, not the caption, on a double-click", () => {
    const onEdit = vi.fn();
    show({ onEdit });
    fireEvent.doubleClick(item(1));
    expect(onEdit.mock.calls).toEqual([["s1.b1.l2"]]);
  });

  it("opens the editor in the label's line", () => {
    show({ editing: startEdit(view, "s1.b1.l1") ?? undefined });
    expect(within(item(0)).getByRole("button", { name: "Lưu" })).toBeTruthy();
    expect(screen.getByText("Mất mát khi huấn luyện.")).toBeTruthy();
  });

  it("can be picked for a set-aside translation", () => {
    const onPick = vi.fn();
    show({ picking: true, onPick, onKeepLabel: vi.fn() });
    fireEvent.click(item(3));
    expect(onPick.mock.calls).toEqual([["s1.b1.l4"]]);
    expect(within(item(3)).queryByRole("button")).toBeNull();
  });

  it("outlines a search hit", () => {
    show({ focus: { blockId: "s1.b1.l2", seq: 1 } });
    expect(item(1).className).toContain("on");
  });
});
