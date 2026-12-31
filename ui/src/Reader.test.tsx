import { fireEvent, render, screen, within } from "@testing-library/react";
import type { ComponentProps } from "react";
import { describe, expect, it, vi } from "vitest";
import "./i18n";
import type { SectionView } from "./api/generated";
import { Reader, readerColumns } from "./Reader";
import { PlaceholderChip, RichText, splitPlaceholders } from "./richText";

const view: SectionView = {
  doc_id: "d",
  section_id: "s1",
  heading: "Background",
  heading_checks: [],
  heading_translation: { origin: "machine", status: "ok", text: "Bối cảnh" },
  level: 1,
  blocks: [
    {
      block: { type: "paragraph", id: "s1.b1", text: "We cite ⟦C1⟧ for ⟦M1⟧." },
      checks: [],
      translation: { origin: "machine", status: "needs_review", text: "Chúng tôi trích ⟦C1⟧." },
    },
    { block: { type: "equation", id: "s1.b2", latex: "a+b" }, checks: [] },
    { block: { type: "paragraph", id: "s1.b3", text: "Untranslated." }, checks: [] },
  ],
  placeholders: {
    C1: { kind: "citation", value: "\\cite{x}" },
    M1: { kind: "math_inline", value: "x^2" },
  },
  placeholder_text: { C1: "[1]" },
};

describe("formatting in rich text", () => {
  const styled = {
    placeholders: {
      F1: { kind: "format" as const, value: "bold" },
      F2: { kind: "format" as const, value: "italic" },
    },
    placeholder_text: {},
  };

  it("wraps the words of each pair, nested", () => {
    const { container } = render(
      <p>
        <RichText text="Ta ⟦F1⟧đề ⟦F2⟧xuất⟦/F2⟧⟦/F1⟧ ⟦F2⟧mới⟦/F2⟧." view={styled} />
      </p>,
    );
    expect(container.querySelector("strong")?.textContent).toBe("đề xuất");
    expect(container.querySelector("strong em")?.textContent).toBe("xuất");
    expect(container.querySelectorAll("em")).toHaveLength(2);
    expect(container.textContent).toBe("Ta đề xuất mới.");
  });

  it("ignores a stray closing mark and ends an open pair with the text", () => {
    const { container } = render(
      <p>
        <RichText text="a⟦/F1⟧ ⟦F2⟧b" view={styled} />
      </p>,
    );
    expect(container.textContent).toBe("a b");
    expect(container.querySelector("em")?.textContent).toBe("b");
  });

  it("shows a lone mark as a chip", () => {
    const { container } = render(<PlaceholderChip id="/F1" view={styled} />);
    expect(container.textContent).toBe("B⟩");
  });
});

describe("splitPlaceholders", () => {
  it("turns tokens into math, labels and text", () => {
    expect(splitPlaceholders("A ⟦M1⟧, ⟦C1⟧ ⟦Z9⟧.", view)).toEqual([
      { kind: "text", text: "A " },
      { kind: "math", latex: "x^2" },
      { kind: "text", text: ", " },
      { kind: "label", text: "[1]" },
      { kind: "text", text: " " },
      { kind: "text", text: "⟦Z9⟧" },
      { kind: "text", text: "." },
    ]);
  });
});

const props = (over: Partial<ComponentProps<typeof Reader>> = {}): ComponentProps<typeof Reader> => ({
  view,
  translationSide: "right",
  layout: "both",
  split: 50,
  onSplit: () => {},
  onSwap: () => {},
  ...over,
});

describe("code and tables", () => {
  it("marks a code block as code, a table not", () => {
    const blocks: SectionView["blocks"] = [
      { block: { type: "code", id: "s1.c", text: "x = 1" }, checks: [] },
      { block: { type: "table", id: "s1.t", markdown: "| a |" }, checks: [] },
    ];
    const { container } = render(<Reader {...props({ view: { ...view, blocks } })} />);
    const pres = [...container.querySelectorAll("pre.code")];
    const code = pres.filter((p) => p.textContent === "x = 1");
    const table = pres.filter((p) => p.textContent === "| a |");
    expect(code.length).toBeGreaterThan(0);
    expect(table.length).toBeGreaterThan(0);
    for (const p of code) expect(p.classList.contains("code-block")).toBe(true);
    for (const p of table) expect(p.classList.contains("code-block")).toBe(false);
  });
});

describe("readerColumns", () => {
  it("sizes the panes for each layout", () => {
    expect(readerColumns("both", 35)).toBe("35% 28px 1fr");
    expect(readerColumns("left", 35)).toBe("1fr 28px 0");
    expect(readerColumns("right", 35)).toBe("0 28px 1fr");
    expect(readerColumns("both", 20, 28, 280, 280)).toBe(
      "max(280px, min(20%, calc(100% - 308px))) 28px 1fr",
    );
    // Keeps room for the right pane: never less than `minRight` px.
    expect(readerColumns("both", 80, 28, 280)).toBe("min(80%, calc(100% - 308px)) 28px 1fr");
  });
});

describe("Reader", () => {
  const cellsOf = (container: HTMLElement, id: string) =>
    Array.from(container.querySelectorAll(`[data-block="${id}"] .cell`)).map((c) =>
      c.classList.contains("translation") ? "translation" : "original",
    );

  it("puts the translation on the chosen side", () => {
    const right = render(<Reader {...props({ translationSide: "right" })} />);
    expect(cellsOf(right.container, "s1.b1")).toEqual(["original", "translation"]);
    right.unmount();
    const left = render(<Reader {...props({ translationSide: "left" })} />);
    expect(cellsOf(left.container, "s1.b1")).toEqual(["translation", "original"]);
  });

  it("outlines both sides of the clicked block, and clears on a second click", () => {
    const { container } = render(<Reader {...props({ translationSide: "right" })} />);
    const row = container.querySelector('[data-block="s1.b1"]') as HTMLElement;
    fireEvent.click(row);
    expect(row.classList.contains("on")).toBe(true);
    fireEvent.click(row);
    expect(row.classList.contains("on")).toBe(false);
  });

  it("outlines the focused block and scrolls to it", () => {
    const scroll = vi.fn();
    Element.prototype.scrollIntoView = scroll;
    const { rerender } = render(<Reader {...props({ focus: { blockId: "s1.b3", seq: 1 } })} />);
    const row = document.querySelector('[data-block="s1.b3"]') as HTMLElement;
    expect(row.classList.contains("on")).toBe(true);
    expect(scroll).toHaveBeenCalledTimes(1);
    rerender(<Reader {...props({ focus: { blockId: "s1.b3", seq: 1 } })} />);
    expect(scroll).toHaveBeenCalledTimes(1);
    rerender(<Reader {...props({ focus: { blockId: "s1.b1", seq: 2 } })} />);
    expect(document.querySelector('[data-block="s1.b1"]')?.classList.contains("on")).toBe(true);
    expect(scroll).toHaveBeenCalledTimes(2);
  });

  it("marks translations that need review and blocks without one", () => {
    const { container, getByText } = render(<Reader {...props({ translationSide: "right" })} />);
    const b1 = container.querySelector('[data-block="s1.b1"] .translated');
    expect(b1?.classList.contains("needs-review")).toBe(true);
    expect(getByText("Chưa dịch")).toBeTruthy();
    expect(b1?.textContent).toContain("Chúng tôi trích [1].");
  });

  it("lists the checks a translation did not pass under it", () => {
    const checked: SectionView = {
      ...view,
      heading_checks: [{ kind: "heading_period" }],
      blocks: [
        {
          block: { type: "paragraph", id: "s1.b1", text: "We have 12 items in the dataset." },
          translation: { origin: "machine", status: "ok", text: "Có các mục." },
          checks: [
            { kind: "numbers", missing: ["12"], added: [] },
            { kind: "term_not_used", source_term: "dataset", target_term: "tập dữ liệu" },
          ],
        },
      ],
    };
    const { container } = render(<Reader {...props({ view: checked })} />);
    const items = (id: string) =>
      Array.from(container.querySelectorAll(`[data-block="${id}"] .checks li`)).map(
        (li) => li.textContent,
      );
    expect(items("s1.b1")).toEqual([
      "Số liệu khác bản gốc: thiếu 12",
      "Chưa dùng thuật ngữ «dataset» → «tập dữ liệu»",
    ]);
    expect(items("s1.h")).toEqual(["Tiêu đề không nên kết thúc bằng dấu chấm"]);
  });

  it('layout "right" with the translation on the right shows only the translation', () => {
    render(<Reader {...props({ layout: "right" })} />);
    expect(screen.queryByText("Untranslated.")).toBeNull();
    expect(screen.getByText("Chưa dịch")).toBeTruthy();
    expect(screen.getByText("Bản dịch")).toBeTruthy();
    expect(screen.queryByText("Bản gốc")).toBeNull();
  });

  it('layout "right" with the translation on the left shows only the original', () => {
    render(<Reader {...props({ layout: "right", translationSide: "left" })} />);
    expect(screen.getByText("Untranslated.")).toBeTruthy();
    expect(screen.queryByText("Chưa dịch")).toBeNull();
    expect(screen.getByText("Bản gốc")).toBeTruthy();
  });

  it("the divider's swap button calls onSwap", () => {
    const onSwap = vi.fn();
    render(<Reader {...props({ onSwap })} />);
    fireEvent.click(screen.getByRole("button", { name: "Đổi bên gốc / dịch" }));
    expect(onSwap).toHaveBeenCalledTimes(1);
  });

  it("ArrowRight on the pane separator calls onSplit(55)", () => {
    const onSplit = vi.fn();
    render(<Reader {...props({ onSplit })} />);
    fireEvent.keyDown(screen.getByRole("separator", { name: "Đổi tỉ lệ hai bên" }), {
      key: "ArrowRight",
    });
    expect(onSplit).toHaveBeenCalledWith(55);
  });

  it("shows progress in the translation header and outlines the units still waiting", () => {
    const { container } = render(
      <Reader
        {...props({
          progress: {
            docId: "d",
            sectionId: "s1",
            total: 2,
            done: 1,
            finished: ["s1.h"],
            failed: 0,
            running: true,
            stopped: false,
          },
        })}
      />,
    );
    expect(screen.getByText("Đang dịch 1/2")).toBeTruthy();
    expect(screen.getByRole("progressbar").getAttribute("aria-valuenow")).toBe("1");
    const waiting = (id: string) =>
      container.querySelector(`[data-block="${id}"]`)?.classList.contains("waiting");
    expect(waiting("s1.h")).toBe(false);
    expect(waiting("s1.b1")).toBe(true);
    expect(waiting("s1.b2")).toBe(false); // an equation is never translated
    expect(waiting("s1.b3")).toBe(true);
  });

  it("says how many units failed once the run ends", () => {
    render(
      <Reader
        {...props({
          progress: {
            docId: "d",
            sectionId: "s1",
            total: 2,
            done: 2,
            finished: ["s1.h", "s1.b1"],
            failed: 1,
            running: false,
            stopped: false,
          },
        })}
      />,
    );
    expect(screen.queryByRole("progressbar")).toBeNull();
    expect(screen.getByText("1 đoạn không dịch được")).toBeTruthy();
  });

  it("says the run was stopped", () => {
    render(
      <Reader
        {...props({
          progress: {
            docId: "d",
            sectionId: "s1",
            total: 3,
            done: 1,
            finished: ["s1.h"],
            failed: 0,
            running: false,
            stopped: true,
          },
        })}
      />,
    );
    expect(screen.getByText("Đã dừng ở 1/3")).toBeTruthy();
  });

  describe("editing", () => {
    const translationCell = (container: HTMLElement, id: string) =>
      container.querySelector(`[data-block="${id}"] .cell.translation`) as HTMLElement;
    const originalCell = (container: HTMLElement, id: string) =>
      container.querySelector(`[data-block="${id}"] .cell.original`) as HTMLElement;

    it("a double-click on a translation asks to edit that unit", () => {
      const onEdit = vi.fn();
      const { container } = render(<Reader {...props({ onEdit })} />);
      fireEvent.doubleClick(translationCell(container, "s1.b1"));
      expect(onEdit).toHaveBeenCalledWith("s1.b1");
      fireEvent.doubleClick(translationCell(container, "s1.h"));
      expect(onEdit).toHaveBeenLastCalledWith("s1.h");
    });

    it("a double-click on the original or an equation does not", () => {
      const onEdit = vi.fn();
      const { container } = render(<Reader {...props({ onEdit })} />);
      fireEvent.doubleClick(originalCell(container, "s1.b1"));
      fireEvent.doubleClick(translationCell(container, "s1.b2"));
      expect(onEdit).not.toHaveBeenCalled();
    });

    const editing = {
      docId: "d",
      sectionId: "s1",
      blockId: "s1.b3",
      source: "Untranslated.",
      initial: "Chưa có.",
      replaces: null,
      fromSetAside: null,
      issues: [],
      saving: false,
      conflict: null,
      error: null,
    };

    it("shows the editor in the row being edited", () => {
      const { container } = render(<Reader {...props({ editing })} />);
      const cell = translationCell(container, "s1.b3");
      expect(cell.querySelector(".block-editor")).not.toBeNull();
      expect(cell.classList.contains("editing")).toBe(true);
      expect(container.querySelectorAll(".block-editor")).toHaveLength(1);
    });

    it("asks under the editor before replacing a translation changed meanwhile", () => {
      const onConfirmReplace = vi.fn();
      const onCancelEdit = vi.fn();
      render(
        <Reader {...props({ editing: { ...editing, conflict: "Khác." }, onConfirmReplace, onCancelEdit })} />,
      );
      const bar = screen.getByRole("group", { name: "Thay bản dịch" });
      fireEvent.click(within(bar).getByRole("button", { name: "Thay" }));
      expect(onConfirmReplace).toHaveBeenCalledTimes(1);
      fireEvent.click(within(bar).getByRole("button", { name: "Huỷ" }));
      expect(onCancelEdit).toHaveBeenCalledTimes(1);
    });

    it("shows a failed save as a notice under the editor", () => {
      render(<Reader {...props({ editing: { ...editing, error: "set_aside_not_found" } })} />);
      expect(screen.getByRole("alert").textContent).toContain("không còn");
    });
  });
});
