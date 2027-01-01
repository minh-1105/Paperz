import { describe, expect, it } from "vitest";
import type { LogMessage } from "../api/generated";
import { cleanLogPath, errorMarks } from "./compileMarks";

const error = (file: string | null, line: number | null, message = "Undefined control sequence."): LogMessage => ({
  severity: "error",
  file,
  line,
  message,
});

describe("cleanLogPath", () => {
  it("takes off ./ and turns backslashes into slashes", () => {
    expect(cleanLogPath("./main.tex")).toBe("main.tex");
    expect(cleanLogPath("././sec/intro.tex")).toBe("sec/intro.tex");
    expect(cleanLogPath(".\\sec\\intro.tex")).toBe("sec/intro.tex");
    expect(cleanLogPath("main.tex")).toBe("main.tex");
  });
});

describe("errorMarks", () => {
  it("keeps the errors of the open file as TeX names it", () => {
    const messages = [error("./main.tex", 4), error("main.tex", 9, "Missing $ inserted."), error("./other.tex", 2)];
    expect(errorMarks(messages, "main.tex")).toEqual([
      { line: 4, message: "Undefined control sequence." },
      { line: 9, message: "Missing $ inserted." },
    ]);
  });

  it("matches files in folders, Windows paths and absolute paths", () => {
    expect(errorMarks([error(".\\sec\\intro.tex", 3)], "sec/intro.tex")).toHaveLength(1);
    expect(errorMarks([error("C:/Users/x/proj/sec/intro.tex", 3)], "sec/intro.tex")).toHaveLength(1);
    expect(errorMarks([error("/home/x/proj/main.tex", 3)], "main.tex")).toHaveLength(1);
  });

  it("matches a bare name (MiKTeX) by the file's name, but not a path in another folder", () => {
    expect(errorMarks([error("intro.tex", 3)], "sec/intro.tex")).toHaveLength(1);
    expect(errorMarks([error("./sec/intro.tex", 3)], "intro.tex")).toHaveLength(0);
    expect(errorMarks([error("./other/intro.tex", 3)], "sec/intro.tex")).toHaveLength(0);
  });

  it("leaves out warnings, messages with no file or line, and everything when no file is open", () => {
    const warning: LogMessage = { severity: "warning", file: "./main.tex", line: 2, message: "Overfull" };
    expect(errorMarks([warning, error(null, 3), error("./main.tex", null)], "main.tex")).toEqual([]);
    expect(errorMarks([error("./main.tex", 3)], null)).toEqual([]);
  });
});
