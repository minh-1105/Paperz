import { beforeEach, expect, it, vi } from "vitest";
import { projectPreview } from "./commands";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke, Channel: vi.fn() }));

beforeEach(() => invoke.mockReset());

it("reads the preview however Tauri hands over the bytes", async () => {
  const pdf = [37, 80, 68, 70];
  invoke.mockResolvedValueOnce(new Uint8Array(pdf).buffer).mockResolvedValueOnce(pdf);
  expect(await projectPreview("p")).toEqual(new Uint8Array(pdf));
  expect(await projectPreview("p")).toEqual(new Uint8Array(pdf));
});

it("has no preview before the first good compile", async () => {
  invoke.mockResolvedValueOnce(new ArrayBuffer(0)).mockResolvedValueOnce([]);
  expect(await projectPreview("p")).toBeNull();
  expect(await projectPreview("p")).toBeNull();
});
