import { describe, expect, it } from "vitest";
import { commonFolder, parentFolder } from "./commonFolder";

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
    expect(commonFolder("D:\\paper-vi", "D:\\paper")).toBeNull();
    expect(commonFolder("D:\\a\\paper-vi", "D:\\a\\paper")).toBe("D:\\a");
  });

  it("keeps a verbatim or network prefix", () => {
    expect(commonFolder("\\\\?\\C:\\x\\vi", "\\\\?\\C:\\x\\en")).toBe("\\\\?\\C:\\x");
    expect(commonFolder("\\\\host\\share\\vi", "\\\\host\\share\\en")).toBe("\\\\host\\share");
  });

  it("is nothing when only a drive or the root is shared", () => {
    expect(commonFolder("D:\\vi", "D:\\en")).toBeNull();
    expect(commonFolder("D:\\vi", "E:\\vi")).toBeNull();
    expect(commonFolder("/vi", "/en")).toBeNull();
  });

  it("keeps case in paths with forward slashes only", () => {
    expect(commonFolder("/home/a/vi", "/home/a/en")).toBe("/home/a");
    expect(commonFolder("/home/A/vi", "/home/a/en")).toBe("/home");
  });
});
