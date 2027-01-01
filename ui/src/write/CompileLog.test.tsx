import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import "../i18n";
import type { ProjectCompile } from "../api/generated";
import { CompileLog, sortMessages } from "./CompileLog";

const result: ProjectCompile = {
  status: "failed",
  millis: 1200,
  preview: false,
  log: "RAW LOG TEXT",
  messages: [
    { severity: "info", file: "main.tex", line: 3, message: "Overfull \\hbox" },
    { severity: "warning", file: null, line: null, message: "Citation `x' undefined" },
    { severity: "error", file: "chapters/a.tex", line: 7, message: "Undefined control sequence." },
  ],
};

describe("CompileLog", () => {
  it("puts errors first, then warnings, then the rest", () => {
    expect(sortMessages(result.messages).map((m) => m.severity)).toEqual([
      "error",
      "warning",
      "info",
    ]);
  });

  it("opens a message's file at its line and shows the raw log", () => {
    const onOpen = vi.fn();
    render(<CompileLog result={result} onOpen={onOpen} />);
    expect(screen.getByText("1 lỗi, 1 cảnh báo")).toBeTruthy();
    fireEvent.click(screen.getByText("Undefined control sequence."));
    expect(onOpen).toHaveBeenCalledWith("chapters/a.tex", 7);
    // A message with no file is not a button.
    expect(screen.getByText("Citation `x' undefined").closest("button")).toBeNull();
    expect(screen.getByText("RAW LOG TEXT")).toBeTruthy();
  });

  it("opens a file TeX named as ./file or with backslashes by the project's name", () => {
    const onOpen = vi.fn();
    const named: ProjectCompile = {
      ...result,
      messages: [
        { severity: "error", file: "./main.tex", line: 4, message: "Missing $ inserted." },
        { severity: "error", file: ".\\sec\\b.tex", line: 2, message: "Extra }." },
      ],
    };
    render(<CompileLog result={named} onOpen={onOpen} />);
    fireEvent.click(screen.getByText("Missing $ inserted."));
    expect(onOpen).toHaveBeenLastCalledWith("main.tex", 4);
    fireEvent.click(screen.getByText("Extra }."));
    expect(onOpen).toHaveBeenLastCalledWith("sec/b.tex", 2);
  });
});
