import { describe, expect, it } from "vitest";
import { commonFolder, isOriginalFile, parentFolder, relativeIn, samePath } from "./commonFolder";

describe("parentFolder", () => {
  it("drops the file name, on either kind of separator", () => {
    expect(parentFolder("D:\\paper\\EN\\main.tex")).toBe("D:\\paper\\EN");
    expect(parentFolder("/home/a/main.tex")).toBe("/home/a");
  });
});

describe("commonFolder", () => {
  it("is the folder that holds both, in Windows paths compared without case", () => {
    expect(commonFolder("D:\\Paper\\VI", "d:\\paper\\EN")).toBe("D:\\Paper");
    expect(commonFolder("D:\\paper", "D:\\paper\\en")).toBe("D:\\paper");
    expect(commonFolder("D:\\paper\\", "D:\\paper")).toBe("D:\\paper");
    expect(commonFolder("D:\\paper-vi", "D:\\paper")).toBe("D:\\");
    expect(commonFolder("D:\\a\\paper-vi", "D:\\a\\paper")).toBe("D:\\a");
  });

  it("keeps a verbatim or network prefix", () => {
    expect(commonFolder("\\\\?\\C:\\x\\vi", "\\\\?\\C:\\x\\en")).toBe("\\\\?\\C:\\x");
    expect(commonFolder("\\\\host\\share\\vi", "\\\\host\\share\\en")).toBe("\\\\host\\share");
  });

  it("is the drive or the root when nothing deeper is shared", () => {
    expect(commonFolder("D:\\vi", "d:\\en")).toBe("D:\\");
    expect(commonFolder("/vi", "/en")).toBe("/");
  });

  it("is nothing across drives, or network paths without a shared host and share", () => {
    expect(commonFolder("D:\\vi", "E:\\vi")).toBeNull();
    expect(commonFolder("\\\\host\\one\\vi", "\\\\host\\two\\vi")).toBeNull();
    expect(commonFolder("\\\\host\\share\\vi", "\\\\other\\share\\vi")).toBeNull();
    expect(commonFolder("\\\\host\\share", "D:\\share")).toBeNull();
  });

  it("keeps case in paths with forward slashes only", () => {
    expect(commonFolder("/home/a/vi", "/home/a/en")).toBe("/home/a");
    expect(commonFolder("/home/A/vi", "/home/a/en")).toBe("/home");
  });
});

describe("relativeIn", () => {
  it("is the rest of the path, with forward slashes", () => {
    expect(relativeIn("D:\\work", "d:\\Work\\en\\a.tex")).toBe("en/a.tex");
    expect(relativeIn("D:\\", "D:\\en/a.tex")).toBe("en/a.tex");
    expect(relativeIn("D:\\work", "D:\\work")).toBe("");
  });
});

describe("samePath", () => {
  it("compares Windows paths without case or separator kind, others as written", () => {
    expect(samePath("D:\\work\\VI/main.tex", "d:/WORK/vi/MAIN.tex")).toBe(true);
    expect(samePath("D:\\work\\VI/main.tex", "D:\\work\\EN\\main.tex")).toBe(false);
    expect(samePath("/home/a/Main.tex", "/home/a/main.tex")).toBe(false);
    expect(samePath("/home/a//main.tex", "/home/a/main.tex")).toBe(true);
  });
});

describe("isOriginalFile", () => {
  it("is the original's .tex or PDF, or what is under its own folder inside the project's", () => {
    expect(isOriginalFile("D:\\paper", "x_en.tex", "D:\\paper\\x_en.tex")).toBe(true);
    expect(isOriginalFile("D:\\paper", "X_EN.pdf", "d:\\paper\\x_en.tex")).toBe(true);
    expect(isOriginalFile("D:\\paper", "x_vi.tex", "D:\\paper\\x_en.tex")).toBe(false);
    expect(isOriginalFile("D:\\paper", "en/fig.png", "D:\\paper\\en\\main.tex")).toBe(true);
    expect(isOriginalFile("D:\\paper", "english/a.tex", "D:\\paper\\en\\main.tex")).toBe(false);
    expect(isOriginalFile("D:\\work\\VI", "main.tex", "D:\\work\\EN\\main.tex")).toBe(false);
    expect(isOriginalFile("/home/a", "x_en.tex", "/home/a/x_en.tex")).toBe(true);
  });
});
