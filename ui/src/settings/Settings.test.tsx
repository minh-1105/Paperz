import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import "../i18n";
import type { LlmSettings } from "../api/generated";
import { Settings, type SettingsApi } from "./Settings";

function fakeApi(start: LlmSettings): SettingsApi & { current: LlmSettings } {
  const api = {
    current: start,
    load: vi.fn(() => Promise.resolve(api.current)),
    setModel: vi.fn((mode: "draft" | "careful", model: string) => {
      api.current = { ...api.current, [mode]: model };
      return Promise.resolve();
    }),
    setOllamaUrl: vi.fn(() => Promise.resolve()),
    setKey: vi.fn((provider: string) => {
      api.current = {
        ...api.current,
        keys: api.current.keys.map((k) => (k.provider === provider ? { ...k, set: true } : k)),
      };
      return Promise.resolve();
    }),
    deleteKey: vi.fn((provider: string) => {
      api.current = {
        ...api.current,
        keys: api.current.keys.map((k) => (k.provider === provider ? { ...k, set: false } : k)),
      };
      return Promise.resolve();
    }),
  };
  return api;
}

const settings: LlmSettings = {
  draft: "ollama::qwen3",
  careful: null,
  ollama_url: "http://localhost:11434/",
  keys: [
    { provider: "anthropic", set: false },
    { provider: "openai", set: true },
    { provider: "gemini", set: false },
  ],
};

describe("Settings", () => {
  it("shows what is set", async () => {
    render(<Settings api={fakeApi(settings)} />);
    const draft = await screen.findByRole("group", { name: "Nháp" });
    expect((within(draft).getByRole("combobox") as HTMLSelectElement).value).toBe("ollama");
    expect((within(draft).getByRole("textbox") as HTMLInputElement).value).toBe("qwen3");
    const careful = screen.getByRole("group", { name: "Cẩn thận" });
    expect(within(careful).getByText("Chưa chọn")).toBeTruthy();
    expect(within(screen.getByRole("group", { name: "OpenAI" })).getByText("Đã lưu")).toBeTruthy();
    expect(within(screen.getByRole("group", { name: "Gemini" })).getByText("Chưa có")).toBeTruthy();
  });

  it("saves a model as provider::model", async () => {
    const api = fakeApi(settings);
    render(<Settings api={api} />);
    const careful = await screen.findByRole("group", { name: "Cẩn thận" });
    fireEvent.change(within(careful).getByRole("combobox"), { target: { value: "openai" } });
    fireEvent.change(within(careful).getByRole("textbox"), { target: { value: " gpt-x " } });
    fireEvent.click(within(careful).getByRole("button", { name: "Lưu" }));
    await waitFor(() => expect(api.setModel).toHaveBeenCalledWith("careful", "openai::gpt-x"));
    expect(await within(careful).findByText("Đã lưu")).toBeTruthy();
  });

  it("stores a key without showing it again", async () => {
    const api = fakeApi(settings);
    render(<Settings api={api} />);
    const gemini = await screen.findByRole("group", { name: "Gemini" });
    const field = within(gemini).getByLabelText("API key cho Gemini") as HTMLInputElement;
    expect(field.type).toBe("password");
    fireEvent.change(field, { target: { value: "g-secret" } });
    fireEvent.click(within(gemini).getByRole("button", { name: "Lưu" }));
    await waitFor(() => expect(api.setKey).toHaveBeenCalledWith("gemini", "g-secret"));
    expect(await within(gemini).findByText("Đã lưu")).toBeTruthy();
    expect(field.value).toBe("");
  });

  it("deletes a key", async () => {
    const api = fakeApi(settings);
    render(<Settings api={api} />);
    const openai = await screen.findByRole("group", { name: "OpenAI" });
    fireEvent.click(within(openai).getByRole("button", { name: "Xoá" }));
    await waitFor(() => expect(api.deleteKey).toHaveBeenCalledWith("openai"));
    expect(await within(openai).findByText("Chưa có")).toBeTruthy();
  });

  it("shows an error under its row", async () => {
    const api = fakeApi(settings);
    vi.mocked(api.setOllamaUrl).mockRejectedValueOnce("\"ftp://x\" is not a valid http(s) base URL");
    render(<Settings api={api} />);
    const ollama = await screen.findByRole("group", { name: "Ollama" });
    fireEvent.change(within(ollama).getByRole("textbox"), { target: { value: "ftp://x" } });
    fireEvent.click(within(ollama).getByRole("button", { name: "Lưu" }));
    expect(await within(ollama).findByText(/not a valid http/)).toBeTruthy();
  });
});
