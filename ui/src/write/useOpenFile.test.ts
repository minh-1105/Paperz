import { act, renderHook, waitFor } from "@testing-library/react";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";
import { useOpenFile, type FileApi } from "./useOpenFile";

function setup(files: Record<string, string>, write?: FileApi["write"]) {
  const api: FileApi = {
    read: vi.fn((_p: string, path: string) =>
      path in files ? Promise.resolve(files[path] ?? "") : Promise.reject("not_text"),
    ),
    write: vi.fn(write ?? (() => Promise.resolve())),
  };
  const hook = renderHook(() => {
    const [path, setPath] = useState<string | null>("a.tex");
    return { path, file: useOpenFile(api, "p", path, setPath) };
  });
  return { api, hook };
}

describe("useOpenFile", () => {
  it("loads the file, tracks edits and saves", async () => {
    const { api, hook } = setup({ "a.tex": "A" });
    await waitFor(() => expect(hook.result.current.file.text).toEqual({ status: "done", value: "A" }));
    expect(hook.result.current.file.dirty).toBe(false);
    act(() => hook.result.current.file.edit("A!"));
    expect(hook.result.current.file.dirty).toBe(true);
    await act(async () => {
      await hook.result.current.file.save();
    });
    expect(api.write).toHaveBeenCalledWith("p", "a.tex", "A!");
    expect(hook.result.current.file.dirty).toBe(false);
    // Editing back to the saved text is clean.
    act(() => hook.result.current.file.edit("A!"));
    expect(hook.result.current.file.dirty).toBe(false);
  });

  it("switching files saves first; a failed save keeps the file open", async () => {
    let fail = true;
    const { api, hook } = setup({ "a.tex": "A", "b.tex": "B" }, () =>
      fail ? Promise.reject("disk full") : Promise.resolve(),
    );
    await waitFor(() => expect(hook.result.current.file.text.status).toBe("done"));
    act(() => hook.result.current.file.edit("A2"));
    let opened = true;
    await act(async () => {
      opened = await hook.result.current.file.open("b.tex");
    });
    expect(opened).toBe(false);
    expect(hook.result.current.path).toBe("a.tex");
    expect(hook.result.current.file.saveError).toBe("disk full");
    expect(hook.result.current.file.dirty).toBe(true);
    fail = false;
    await act(async () => {
      opened = await hook.result.current.file.open("b.tex");
    });
    expect(opened).toBe(true);
    expect(api.write).toHaveBeenLastCalledWith("p", "a.tex", "A2");
    expect(hook.result.current.path).toBe("b.tex");
    await waitFor(() => expect(hook.result.current.file.text).toEqual({ status: "done", value: "B" }));
    expect(hook.result.current.file.dirty).toBe(false);
  });

  it("a deleted open file closes without saving", async () => {
    const { api, hook } = setup({ "a.tex": "A" });
    await waitFor(() => expect(hook.result.current.file.text.status).toBe("done"));
    act(() => hook.result.current.file.edit("A2"));
    act(() => hook.result.current.file.discard());
    expect(hook.result.current.path).toBeNull();
    expect(api.write).not.toHaveBeenCalled();
  });

  it("a file that is not text fails with its code", async () => {
    const { hook } = setup({});
    await waitFor(() =>
      expect(hook.result.current.file.text).toEqual({ status: "failed", message: "not_text" }),
    );
  });
});
