# Multi-provider LLM support: design

Status: approved and built (2026-12-14)

## Intent

PaperZ can only translate with `MockProvider` today. The user wants to connect several LLM providers: Claude, OpenAI, Gemini and local models through Ollama. This also unblocks `translate_section` over MCP, the last missing tool of phase 1. The backend is finished before the UI is built.

## Goals

- Translate a section with any of the four providers.
- Choose a provider and model per translation mode (`draft`, `careful`).
- Keep API keys in the OS keychain only.
- Record tokens for every block, and cost where the price is known.
- `translate_section` works over MCP, with settings that can be made before there is a UI.

## Non-goals

- The Reviewer. Until phase 4, `careful` only means "use the model chosen for careful".
- Streaming, prompt caching, batch APIs, provider-specific JSON modes.
- Other providers (OpenRouter, DeepSeek…). The design leaves room for them.
- A settings UI.

## Must not happen

- Paper content reaches a provider the user did not choose. There is **no automatic fallback** between providers.
- An API key or paper content appears in a log, an error message or the database's settings.
- An external agent changes the provider, model or keys.

## Approaches

| Approach | Trade-off |
|---|---|
| **A. `genai` behind our `LlmProvider` trait (chosen by the user)** | One library for all four, native protocols, easy to extend. Pre-1.0, so it is confined to one file |
| B. Our own clients on `reqwest` | Full control, but four APIs to write and maintain |
| C. Everything through OpenAI-compatible endpoints | Least code, but loses native Claude and Gemini features |

## Design

Everything below is the author's proposal unless the conversation is cited.

### 1. `crates/llm`: `GenaiProvider`

- `ProviderKind`: `anthropic`, `openai`, `gemini`, `ollama`. `ModelRef` is a kind plus a model name, written `anthropic::<model>`. Text without a known provider is an error; `genai`'s guessing by name (unknown names go to Ollama) is never used.
- `GenaiProvider` is one concrete type for all four kinds, so `Pipeline<GenaiProvider>` works at runtime without `dyn` or an enum wrapper. It is built from a kind, an optional key and an optional base URL (Ollama, and fake servers in tests).
- It is the only file that uses `genai` types. The key is passed explicitly; environment variables are never read.
- For OpenAI, `genai` has two adapters (Chat Completions and Responses). Let it pick between those two by model name (Gemini has two as well); any other guess is ignored and the request still goes to the chosen provider.
- **Timeouts:** connect 10 s; whole request 5 min, or 15 min for Ollama, where loading a model is slow.
- **Retries:** HTTP 429, 500, 502, 503, 504 and 529, at most 3 times. Wait for `retry-after` if given (capped at 60 s), else 2, 4, 8 s. Other failures return at once. This is separate from the Translator's retries of rejected answers.
- **Errors:** mapped to `LlmError` with our own text: provider, status and a short reason. `genai` errors can contain the request and response bodies, so they are never displayed or logged. Add variants for a missing key, an unknown model and an unreachable server ("is Ollama running?").
- `mcp-server` silences `genai`'s own log output, whatever `RUST_LOG` says.

### 2. Keys

- `paperz_llm::keys`: get, set and delete through `keyring`, service `paperz`, one entry per provider. A small trait lets tests use an in-memory store. Ollama needs no key.
- `keyring` 4 needs Rust 1.88, as `rmcp` already does. Raise `rust-version` to 1.88 for `llm`, `agents` and `pipeline`, and fix the clippy lints that turn on. `core` stays at 1.85.

### 3. Settings

Stored in the existing `settings` table, so there is no migration:

| Key | Example |
|---|---|
| `llm.model.draft` | `ollama::<model>` |
| `llm.model.careful` | `anthropic::<model>` |
| `llm.ollama.base_url` | `http://localhost:11434/` (default) |

There is no default model. An unset mode gives an error that says how to set it.

Until there is a UI, the `mcp-server` binary gets subcommands, each taking `--data-dir` where it needs the library:

```
mcp-server set-key anthropic          # reads the key from stdin, never from an argument
mcp-server delete-key anthropic
mcp-server set-model draft ollama::<model>
mcp-server set-ollama-url <url>
mcp-server show-config                # models, and whether a key is set; never the key
```

These are commands for the user, not MCP tools.

### 4. Pipeline

- A function builds the `GenaiProvider`, `Translator` and `Pipeline` for a mode from the settings and the key store.
- The cache's `model_id` becomes `<provider>::<model>`, so the same name at two providers does not share translations. Only mock translations exist so far; no migration.
- `translations.model` is stored in the same form. `llm_usage` already has separate provider and model columns.

### 5. Cost

- `crates/llm` gets a small price table (USD per million input and output tokens, with the date checked), filled from the providers' official price pages during implementation.
- Ollama costs 0. A model missing from the table gives `cost_usd = NULL`, never a guess. Tokens are always stored.
- The cost is an estimate: discounts such as automatic prompt caching are ignored.

### 6. `translate_section` over MCP

- Input: paper, section, `mode`, `retranslate` (default false). Output: the per-block reports plus the model used.
- The description says that it sends the section to the configured provider and may cost money.
- It never offers `user_confirmed_overwrite`, so human translations are always kept.
- `import_arxiv` and `translate_section` take the same lock inside the server. Otherwise a re-import during a translation can put a translation on the wrong text (known limitation in `handoff.md`). This does not protect against a second process, such as the future app.

## Known limit: Ollama's context size

`genai` 0.7.7 cannot send Ollama's `num_ctx`. If the model's context is too small, Ollama may cut the prompt without an error. Document setting it on the Ollama side (`OLLAMA_CONTEXT_LENGTH` or a Modelfile). The placeholder check catches some of the damage, not all.

## Testing

- Unit tests use `MockProvider`, the in-memory key store and a fake local HTTP server. The fake server covers, per provider: request shape, usage, 401, 429 with `retry-after`, and 5xx.
- A test checks that neither the key nor the paper text appears in any error message.
- One `#[ignore]` test per provider calls the real API, run by hand.
- Last step, by the user: translate one section with a real model, then the trial with Claude Desktop.

## Dependencies

- `genai` 0.7.7 (MIT OR Apache-2.0): replaces the planned `ollama-rs` as well.
- `keyring` 4.2.0 (MIT OR Apache-2.0): already required by `agents.md`.

## Docs to update

`architecture.md` §5.2 (cache key), §6.2, §6.4, §6.5 and §8.1; `agents.md` (commands); `handoff.md`.

## Left to the builder

Module layout, exact error wording, and how the fake server is written, as long as it adds no large dependency.
