import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import "../i18n";
import type { ProjectMeta } from "../api/generated";
import { pickNewTexFile } from "../api/commands";
import { NewProject } from "./NewProject";

vi.mock("../api/commands", () => ({ pickNewTexFile: vi.fn() }));

const meta: ProjectMeta = {
  id: "luan-van",
  name: "Luận văn",
  created_at: "2026-12-16T00:00:00.000Z",
  main_file: "main.tex",
  engine: "xe_latex",
};

describe("NewProject", () => {
  it("creates a XeLaTeX project by default and opens it", async () => {
    const onCreate = vi.fn(() => Promise.resolve(meta));
    const onDone = vi.fn();
    render(<NewProject paper={null} onCreate={onCreate} onCreateFromPaper={vi.fn()} onDone={onDone} />);
    const create = screen.getByRole("button", { name: "Tạo" }) as HTMLButtonElement;
    expect(create.disabled).toBe(true);
    fireEvent.change(screen.getByLabelText("Tên dự án"), { target: { value: " Luận văn " } });
    fireEvent.click(create);
    expect(onCreate).toHaveBeenCalledWith("Luận văn", "xe_latex");
    await vi.waitFor(() => expect(onDone).toHaveBeenCalledWith(meta));
  });

  it("shows a failure and lets you try again", async () => {
    const onCreate = vi.fn(() => Promise.reject("disk full"));
    render(<NewProject paper={null} onCreate={onCreate} onCreateFromPaper={vi.fn()} onDone={() => {}} />);
    fireEvent.change(screen.getByLabelText("Tên dự án"), { target: { value: "Notes" } });
    fireEvent.change(screen.getByLabelText("Bộ biên dịch"), { target: { value: "pdf_latex" } });
    fireEvent.keyDown(screen.getByLabelText("Tên dự án"), { key: "Enter" });
    expect(onCreate).toHaveBeenCalledWith("Notes", "pdf_latex");
    expect(await screen.findByRole("alert")).toBeTruthy();
    expect((screen.getByRole("button", { name: "Tạo" }) as HTMLButtonElement).disabled).toBe(false);
  });

  it("writes a new .tex where the user saves it, and opens that file", async () => {
    vi.mocked(pickNewTexFile).mockResolvedValue("D:\\notes\\bai.tex");
    const onCreate = vi.fn();
    const opened = { project: { ...meta, folder: "D:\\notes", main_file: "bai.tex" }, file: "bai.tex" };
    const onCreateTexFile = vi.fn(() => Promise.resolve(opened));
    const onDone = vi.fn();
    render(
      <NewProject
        paper={null}
        onCreate={onCreate}
        onCreateFromPaper={vi.fn()}
        onCreateTexFile={onCreateTexFile}
        onDone={onDone}
      />,
    );
    fireEvent.click(screen.getByLabelText("Một tệp .tex trên máy"));
    fireEvent.change(screen.getByLabelText("Bộ biên dịch"), { target: { value: "pdf_latex" } });
    // The file is named in the save dialog; the field only suggests a name.
    const create = screen.getByRole("button", { name: "Tạo và chọn chỗ lưu…" }) as HTMLButtonElement;
    expect(create.disabled).toBe(false);
    fireEvent.change(screen.getByLabelText("Tên tệp"), { target: { value: "bai" } });
    fireEvent.click(create);
    expect(pickNewTexFile).toHaveBeenCalledWith("bai.tex");
    await vi.waitFor(() => expect(onDone).toHaveBeenCalledWith(opened.project, "bai.tex"));
    expect(onCreateTexFile).toHaveBeenCalledWith("D:\\notes\\bai.tex", "pdf_latex");
    expect(onCreate).not.toHaveBeenCalled();
  });

  it("does nothing when the save dialog is closed, and says when the file exists", async () => {
    vi.mocked(pickNewTexFile).mockResolvedValueOnce(null).mockResolvedValueOnce("D:\\a.tex");
    const onCreateTexFile = vi.fn(() => Promise.reject("exists"));
    const onDone = vi.fn();
    render(
      <NewProject
        paper={null}
        onCreate={vi.fn()}
        onCreateFromPaper={vi.fn()}
        onCreateTexFile={onCreateTexFile}
        onDone={onDone}
      />,
    );
    fireEvent.click(screen.getByLabelText("Một tệp .tex trên máy"));
    const create = screen.getByRole("button", { name: "Tạo và chọn chỗ lưu…" }) as HTMLButtonElement;
    fireEvent.click(create);
    await vi.waitFor(() => expect(create.disabled).toBe(false));
    expect(onCreateTexFile).not.toHaveBeenCalled();
    fireEvent.click(create);
    expect((await screen.findByRole("alert")).textContent).toContain("Đã có tệp tên này");
    expect(onDone).not.toHaveBeenCalled();
  });

  it("opens an existing .tex at the file picked", async () => {
    const opened = { project: { ...meta, folder: "D:\\thesis" }, file: "intro.tex" };
    const onDone = vi.fn();
    render(
      <NewProject
        paper={null}
        onCreate={vi.fn()}
        onCreateFromPaper={vi.fn()}
        onOpenTex={() => Promise.resolve(opened)}
        onDone={onDone}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Mở tệp .tex có sẵn trên máy…" }));
    await vi.waitFor(() => expect(onDone).toHaveBeenCalledWith(opened.project, "intro.tex"));
  });

  it("without an open paper offers no start choice", () => {
    render(<NewProject paper={null} onCreate={vi.fn()} onCreateFromPaper={vi.fn()} onDone={() => {}} />);
    expect(screen.queryByText("Bắt đầu từ")).toBeNull();
  });

  it("makes a project from the open paper in the chosen language", async () => {
    const onCreate = vi.fn();
    const onCreateFromPaper = vi.fn(() => Promise.resolve({ project: meta, untranslated: 3 }));
    const onDone = vi.fn();
    render(
      <NewProject
        paper={{ docId: "sha256:p", title: "Attention" }}
        fromPaper
        onCreate={onCreate}
        onCreateFromPaper={onCreateFromPaper}
        onDone={onDone}
      />,
    );
    expect((screen.getByLabelText(/Bài báo đang mở: Attention/) as HTMLInputElement).checked).toBe(true);
    expect(screen.queryByLabelText("Bộ biên dịch")).toBeNull();
    // An empty name is fine: it takes the paper's title.
    expect((screen.getByLabelText("Tên dự án") as HTMLInputElement).placeholder).toBe("Attention");
    fireEvent.change(screen.getByLabelText("Ngôn ngữ"), { target: { value: "bilingual" } });
    fireEvent.click(screen.getByRole("button", { name: "Tạo" }));
    expect(onCreateFromPaper).toHaveBeenCalledWith("sha256:p", "", "bilingual");
    expect(onCreate).not.toHaveBeenCalled();
    await vi.waitFor(() => expect(onDone).toHaveBeenCalledWith(meta));
  });

  it("can still make an empty project when a paper is open", () => {
    const onCreate = vi.fn(() => Promise.resolve(meta));
    render(
      <NewProject
        paper={{ docId: "sha256:p", title: "Attention" }}
        onCreate={onCreate}
        onCreateFromPaper={vi.fn()}
        onDone={() => {}}
      />,
    );
    expect((screen.getByLabelText("Dự án trống") as HTMLInputElement).checked).toBe(true);
    expect((screen.getByRole("button", { name: "Tạo" }) as HTMLButtonElement).disabled).toBe(true);
    fireEvent.click(screen.getByLabelText(/Bài báo đang mở/));
    expect((screen.getByRole("button", { name: "Tạo" }) as HTMLButtonElement).disabled).toBe(false);
  });
  it("a LaTeX paper starts in its own layout, and a refusal is worded", async () => {
    const onCreateFromSource = vi.fn(() => Promise.reject("refused:main.tex:3"));
    const onCreateFromPaper = vi.fn();
    render(
      <NewProject
        paper={{ docId: "sha256:p", title: "Attention", latex: true }}
        fromPaper
        onCreate={vi.fn()}
        onCreateFromPaper={onCreateFromPaper}
        onCreateFromSource={onCreateFromSource}
        onDone={() => {}}
      />,
    );
    expect((screen.getByLabelText("Ngôn ngữ") as HTMLSelectElement).value).toBe("layout");
    fireEvent.click(screen.getByRole("button", { name: "Tạo" }));
    expect(onCreateFromSource).toHaveBeenCalledWith("sha256:p", "", "place");
    expect(onCreateFromPaper).not.toHaveBeenCalled();
    expect((await screen.findByRole("alert")).textContent).toContain("main.tex:3");
  });

  it("a paper with neither LaTeX nor a PDF (JATS) is not offered its own layout", () => {
    render(
      <NewProject
        paper={{ docId: "sha256:p", title: "Attention", latex: false }}
        fromPaper
        onCreate={vi.fn()}
        onCreateFromPaper={vi.fn()}
        onCreateFromSource={vi.fn()}
        onDone={() => {}}
      />,
    );
    const select = screen.getByLabelText("Ngôn ngữ") as HTMLSelectElement;
    expect(select.value).toBe("translated");
    expect([...select.options].some((o) => o.value === "layout")).toBe(false);
  });

  it("a PDF paper starts over its own pages, and a missing layout is explained", async () => {
    const onCreateFromPdf = vi.fn(() => Promise.reject("no_layout"));
    const onCreateFromSource = vi.fn();
    render(
      <NewProject
        paper={{ docId: "sha256:p", title: "Attention", pdf: true }}
        fromPaper
        onCreate={vi.fn()}
        onCreateFromPaper={vi.fn()}
        onCreateFromSource={onCreateFromSource}
        onCreateFromPdf={onCreateFromPdf}
        onDone={() => {}}
      />,
    );
    expect((screen.getByLabelText("Ngôn ngữ") as HTMLSelectElement).value).toBe("layout");
    expect(screen.getByText(/chính các trang PDF/)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Tạo" }));
    expect(onCreateFromPdf).toHaveBeenCalledWith("sha256:p", "", "place");
    expect(onCreateFromSource).not.toHaveBeenCalled();
    expect((await screen.findByRole("alert")).textContent).toContain("nhập lại file PDF");
  });

  it("remembers per paper what to do with the words in figures", () => {
    localStorage.clear();
    const onCreateFromPdf = vi.fn(() => new Promise<never>(() => {}));
    const open = (docId: string) =>
      render(
        <NewProject
          paper={{ docId, title: "Attention", pdf: true }}
          fromPaper
          onCreate={vi.fn()}
          onCreateFromPaper={vi.fn()}
          onCreateFromPdf={onCreateFromPdf}
          onDone={() => {}}
        />,
      );
    const select = () => screen.getByLabelText("Chữ trong hình và bảng") as HTMLSelectElement;
    const first = open("sha256:p");
    fireEvent.change(select(), { target: { value: "key_only" } });
    fireEvent.click(screen.getByRole("button", { name: "Tạo" }));
    expect(onCreateFromPdf).toHaveBeenCalledWith("sha256:p", "", "key_only");
    first.unmount();
    const again = open("sha256:p");
    expect(select().value).toBe("key_only");
    // A regenerated project has no such choice.
    fireEvent.change(screen.getByLabelText("Ngôn ngữ"), { target: { value: "translated" } });
    expect(screen.queryByLabelText("Chữ trong hình")).toBeNull();
    again.unmount();
    open("sha256:other");
    expect(select().value).toBe("place");
  });

  it("can translate what is missing first, then make the translated PDF", async () => {
    const onCreateFromSource = vi.fn(() =>
      Promise.resolve({ project: meta, units: [], translated: 9, culprits: [], original_fails: false }),
    );
    const onTranslateFirst = vi.fn();
    const onDone = vi.fn();
    render(
      <NewProject
        paper={{ docId: "sha256:p", title: "Attention", latex: true }}
        fromPaper
        untranslated={27}
        onCreate={vi.fn()}
        onCreateFromPaper={vi.fn()}
        onCreateFromSource={onCreateFromSource}
        onTranslateFirst={onTranslateFirst}
        onDone={onDone}
      />,
    );
    // Off until ticked once (it costs model calls), then remembered.
    localStorage.removeItem("paperz.translateFirst");
    const first = screen.getByLabelText(/Dịch 27 đoạn còn thiếu trước/) as HTMLInputElement;
    expect(first.checked).toBe(false);
    fireEvent.click(first);
    expect(localStorage.getItem("paperz.translateFirst")).toBe("1");
    fireEvent.click(screen.getByRole("button", { name: "Tạo" }));
    // The form hands the making over: nothing is made until the translation is done.
    expect(onCreateFromSource).not.toHaveBeenCalled();
    expect(onTranslateFirst).toHaveBeenCalledTimes(1);
    const make = onTranslateFirst.mock.lastCall?.[0] as () => Promise<ProjectMeta>;
    await expect(make()).resolves.toEqual(meta);
    // The label setting is the paper's saved one (earlier tests change it).
    expect(onCreateFromSource).toHaveBeenCalledWith("sha256:p", "", expect.any(String));
    expect(onDone).not.toHaveBeenCalled();
  });

  it("makes the PDF at once when the option is off or nothing is missing", async () => {
    const onCreateFromSource = vi.fn(() =>
      Promise.resolve({ project: meta, units: [], translated: 9, culprits: [], original_fails: false }),
    );
    const onTranslateFirst = vi.fn();
    const onDone = vi.fn();
    const { unmount } = render(
      <NewProject
        paper={{ docId: "sha256:p", title: "Attention", latex: true }}
        fromPaper
        untranslated={3}
        onCreate={vi.fn()}
        onCreateFromPaper={vi.fn()}
        onCreateFromSource={onCreateFromSource}
        onTranslateFirst={onTranslateFirst}
        onDone={onDone}
      />,
    );
    const first = screen.getByLabelText(/Dịch 3 đoạn còn thiếu trước/) as HTMLInputElement;
    if (first.checked) fireEvent.click(first);
    expect(localStorage.getItem("paperz.translateFirst")).not.toBe("1");
    fireEvent.click(screen.getByRole("button", { name: "Tạo" }));
    expect(onTranslateFirst).not.toHaveBeenCalled();
    await vi.waitFor(() => expect(onDone).toHaveBeenCalledWith(meta));
    unmount();
    render(
      <NewProject
        paper={{ docId: "sha256:p", title: "Attention", latex: true }}
        fromPaper
        untranslated={0}
        onCreate={vi.fn()}
        onCreateFromPaper={vi.fn()}
        onCreateFromSource={onCreateFromSource}
        onTranslateFirst={onTranslateFirst}
        onDone={onDone}
      />,
    );
    expect(screen.queryByLabelText(/còn thiếu trước/)).toBeNull();
  });

  it("offers no translation first for the English original", () => {
    render(
      <NewProject
        paper={{ docId: "sha256:p", title: "Attention" }}
        fromPaper
        untranslated={5}
        onCreate={vi.fn()}
        onCreateFromPaper={vi.fn()}
        onTranslateFirst={vi.fn()}
        onDone={() => {}}
      />,
    );
    expect(screen.getByLabelText(/Dịch 5 đoạn còn thiếu trước/)).toBeTruthy();
    fireEvent.change(screen.getByLabelText("Ngôn ngữ"), { target: { value: "original" } });
    expect(screen.queryByLabelText(/còn thiếu trước/)).toBeNull();
  });
});
