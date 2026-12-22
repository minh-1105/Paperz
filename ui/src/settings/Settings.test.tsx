import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import "../i18n";
import type { AgentConnection, LlmSettings, TexSettings } from "../api/generated";
import { Settings, type SettingsApi } from "./Settings";

const miktex: TexSettings = {
  status: {
    install: { bin_dir: "C:\\MiKTeX\\bin\\x64", distribution: "miktex", version: "25.12" },
    engines: ["pdf_latex", "xe_latex"],
    bibtex: true,
    biber: false,
    synctex: true,
  },
  timeout_secs: 60,
};
const noTex: TexSettings = {
  status: { install: null, engines: [], bibtex: false, biber: false, synctex: false },
  timeout_secs: 60,
};

const connected: AgentConnection = {
  mcp_server: "C:\\Program Files\\PaperZ\\mcp-server.exe",
  data_dir: "C:\\Users\\a\\AppData\\Roaming\\app.paperz.desktop",
  desktop_config: '{\n  "mcpServers": {\n    "paperz": {}\n  }\n}',
  code_command: "claude mcp add paperz -- mcp-server.exe --data-dir lib",
};

function fakeApi(
  start: LlmSettings,
  tex: TexSettings = miktex,
  agent: AgentConnection = connected,
): SettingsApi & { current: LlmSettings } {
  const api = {
    current: start,
    agentConnection: vi.fn(() => Promise.resolve(agent)),
    loadTex: vi.fn(() => Promise.resolve(tex)),
    rediscoverTex: vi.fn(() => Promise.resolve(tex)),
    setCompileTimeout: vi.fn((secs: number) =>
      secs < 10 ? Promise.reject("the compile timeout must be between 10 and 600 seconds, not 5") : Promise.resolve(),
    ),
    load: vi.fn(() => Promise.resolve(api.current)),
    setModel: vi.fn((mode: "draft" | "careful", model: string) => {
      api.current = { ...api.current, [mode]: model };
      return Promise.resolve();
    }),
    setReviewModel: vi.fn((model: string | null) => {
      api.current = { ...api.current, review: model };
      return Promise.resolve();
    }),
    listModels: vi.fn(() => Promise.resolve<string[]>([])),
    checkModel: vi.fn(() => Promise.resolve()),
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
  review: null,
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
    // Only the old draft model is set: it is the one in use.
    const model = await screen.findByRole("group", { name: "Model" });
    expect((within(model).getByRole("combobox") as HTMLSelectElement).value).toBe("ollama");
    expect((within(model).getByRole("textbox") as HTMLInputElement).value).toBe("qwen3");
    expect(within(screen.getByRole("group", { name: "OpenAI" })).getByText("Đã lưu")).toBeTruthy();
    expect(within(screen.getByRole("group", { name: "Gemini" })).getByText("Chưa có")).toBeTruthy();
  });

  it("says when no model is chosen", async () => {
    render(<Settings api={fakeApi({ ...settings, draft: null })} />);
    const model = await screen.findByRole("group", { name: "Model" });
    expect(within(model).getByText("Chưa chọn")).toBeTruthy();
  });

  it("reviews with the translation model unless another is chosen, and can go back to it", async () => {
    const api = fakeApi(settings);
    render(<Settings api={api} />);
    const row = await screen.findByRole("group", { name: "Model rà soát" });
    expect(within(row).getByText("Dùng model dịch")).toBeTruthy();
    expect(within(row).queryByRole("button", { name: "Dùng lại model dịch" })).toBeNull();
    fireEvent.change(within(row).getByRole("combobox"), { target: { value: "openai" } });
    fireEvent.change(within(row).getByRole("textbox"), { target: { value: "gpt-big" } });
    fireEvent.click(within(row).getByRole("button", { name: "Lưu" }));
    await waitFor(() => expect(api.setReviewModel).toHaveBeenCalledWith("openai::gpt-big"));
    expect(await within(row).findByText("Đã lưu, chạy được (1 giây)")).toBeTruthy();
    expect(api.setModel).not.toHaveBeenCalled();
    fireEvent.click(await within(row).findByRole("button", { name: "Dùng lại model dịch" }));
    await waitFor(() => expect(api.setReviewModel).toHaveBeenLastCalledWith(null));
    expect(await within(row).findByText("Dùng model dịch")).toBeTruthy();
  });

  it("saves a model as provider::model", async () => {
    const api = fakeApi(settings);
    render(<Settings api={api} />);
    const model = await screen.findByRole("group", { name: "Model" });
    fireEvent.change(within(model).getByRole("combobox"), { target: { value: "openai" } });
    fireEvent.change(within(model).getByRole("textbox"), { target: { value: " gpt-x " } });
    fireEvent.click(within(model).getByRole("button", { name: "Lưu" }));
    await waitFor(() => expect(api.setModel).toHaveBeenCalledWith("careful", "openai::gpt-x"));
    expect(await within(model).findByText("Đã lưu, chạy được (1 giây)")).toBeTruthy();
    expect(api.checkModel).toHaveBeenCalledWith("openai::gpt-x");
  });

  it("offers the provider's models, and marks a saved one it does not have", async () => {
    const api = fakeApi({
      ...settings,
      careful: "gemini::gemini-old",
      keys: [{ provider: "gemini", set: true }],
    });
    vi.mocked(api.listModels).mockResolvedValue(["gemini-new", "gemini-lite"]);
    render(<Settings api={api} />);
    const row = await screen.findByRole("group", { name: "Model" });
    await within(row).findByRole("option", { name: "gemini-old (không có trong danh sách)" });
    expect(api.listModels).toHaveBeenCalledWith("gemini");
    const list = within(row).getByRole("combobox", { name: "Tên model" });
    fireEvent.change(list, { target: { value: "gemini-lite" } });
    fireEvent.click(within(row).getByRole("button", { name: "Lưu" }));
    await waitFor(() => expect(api.setModel).toHaveBeenCalledWith("careful", "gemini::gemini-lite"));
    await within(row).findByText(/chạy được/);
    fireEvent.change(list, { target: { value: "" } });
    expect(within(row).getByRole("textbox", { name: "Tên model" })).toBeTruthy();
  });

  it("does not ask a provider without a key for its models", async () => {
    const api = fakeApi({ ...settings, careful: "gemini::x" });
    render(<Settings api={api} />);
    await screen.findByRole("group", { name: "Model" });
    expect(api.listModels).not.toHaveBeenCalled();
  });

  it("checks a model without saving it, and says why it failed", async () => {
    const api = fakeApi(settings);
    vi.mocked(api.checkModel).mockRejectedValueOnce("unknown_model:ollama:qwen3:8b");
    render(<Settings api={api} />);
    const row = await screen.findByRole("group", { name: "Model" });
    fireEvent.click(within(row).getByRole("button", { name: "Kiểm tra" }));
    expect(await within(row).findByText(/ollama không có model qwen3:8b/)).toBeTruthy();
    expect(api.setModel).not.toHaveBeenCalled();
  });

  it("takes an API key out of the model field and says where it goes", async () => {
    const api = fakeApi(settings);
    vi.mocked(api.setModel).mockRejectedValueOnce("model_is_key");
    render(<Settings api={api} />);
    const model = await screen.findByRole("group", { name: "Model" });
    const field = within(model).getByRole("textbox") as HTMLInputElement;
    fireEvent.change(field, { target: { value: "AIzaNotARealKey0000000" } });
    fireEvent.click(within(model).getByRole("button", { name: "Lưu" }));
    expect(await within(model).findByText(/không phải tên model/)).toBeTruthy();
    expect(field.value).toBe("");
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

  describe("TeX", () => {
    it("shows the TeX found and which programs it has", async () => {
      render(<Settings api={fakeApi(settings)} />);
      const found = await screen.findByRole("group", { name: "TeX trên máy" });
      expect(await within(found).findByText("MiKTeX 25.12")).toBeTruthy();
      expect(within(found).getByText("C:\\MiKTeX\\bin\\x64")).toBeTruthy();
      const item = (name: string) => within(found).getByText(name).closest("li")?.className;
      expect(item("XeLaTeX")).toBe("on");
      expect(item("LuaLaTeX")).toBe("off");
      expect(item("Biber")).toBe("off");
    });

    it("shows the Tectonic shipped with the app, and what it cannot do", async () => {
      const tectonic: TexSettings = {
        status: {
          install: {
            bin_dir: "C:\\Program Files\\PaperZ",
            distribution: "tectonic",
            version: "0.17.0",
            cache_dir: "C:\\lib\\tectonic-cache",
          },
          engines: ["xe_latex"],
          bibtex: true,
          biber: false,
          synctex: false,
        },
        timeout_secs: 60,
      };
      render(<Settings api={fakeApi(settings, tectonic)} />);
      const found = await screen.findByRole("group", { name: "TeX trên máy" });
      expect(await within(found).findByText("Tectonic 0.17.0 (đi kèm PaperZ)")).toBeTruthy();
      expect(within(found).getByText(/tải các gói TeX/)).toBeTruthy();
      expect(within(found).queryByText("C:\\Program Files\\PaperZ")).toBeNull();
    });

    it("says how to get TeX when none is found, and looks again", async () => {
      const api = fakeApi(settings, noTex);
      render(<Settings api={api} />);
      expect(await screen.findByText(/Không tìm thấy TeX trên máy/)).toBeTruthy();
      vi.mocked(api.rediscoverTex).mockResolvedValue(miktex);
      fireEvent.click(screen.getByRole("button", { name: "Dò lại" }));
      expect(await screen.findByText("MiKTeX 25.12")).toBeTruthy();
      expect(api.rediscoverTex).toHaveBeenCalledTimes(1);
    });

    it("saves the compile timeout, and shows a refusal", async () => {
      const api = fakeApi(settings);
      render(<Settings api={api} />);
      const row = await screen.findByRole("group", { name: "Thời gian tối đa mỗi lần biên dịch" });
      const input = within(row).getByRole("spinbutton");
      expect((input as HTMLInputElement).value).toBe("60");
      fireEvent.change(input, { target: { value: "5" } });
      fireEvent.click(within(row).getByRole("button", { name: "Lưu" }));
      expect(await within(row).findByRole("alert")).toBeTruthy();
      fireEvent.change(input, { target: { value: "90" } });
      fireEvent.click(within(row).getByRole("button", { name: "Lưu" }));
      expect(api.setCompileTimeout).toHaveBeenLastCalledWith(90);
      expect(await within(row).findByText("Đã lưu")).toBeTruthy();
    });
  });
});

describe("Settings: translating with your own Claude", () => {
  it("shows what to paste into Claude Desktop and Claude Code, and copies it", async () => {
    const writeText = vi.fn(() => Promise.resolve());
    Object.assign(navigator, { clipboard: { writeText } });
    render(<Settings api={fakeApi(settings)} />);
    const desktop = await screen.findByRole("group", { name: "Claude Desktop" });
    expect(within(desktop).getByText(/"mcpServers"/)).toBeTruthy();
    fireEvent.click(within(desktop).getByRole("button", { name: "Chép" }));
    await waitFor(() => expect(within(desktop).getByRole("status").textContent).toBe("Đã chép"));
    expect(writeText).toHaveBeenCalledWith(connected.desktop_config);
    const code = screen.getByRole("group", { name: "Claude Code" });
    expect(within(code).getByText(connected.code_command ?? "")).toBeTruthy();
  });

  it("says when mcp-server is missing, with nothing to copy", async () => {
    const missing: AgentConnection = {
      mcp_server: null,
      data_dir: "lib",
      desktop_config: null,
      code_command: null,
    };
    render(<Settings api={fakeApi(settings, miktex, missing)} />);
    expect(await screen.findByText(/Không tìm thấy chương trình mcp-server/)).toBeTruthy();
    expect(screen.queryByRole("group", { name: "Claude Desktop" })).toBeNull();
  });
});
