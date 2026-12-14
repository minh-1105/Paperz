# Multi-provider LLM Implementation Plan

> Executed inline in one session (the user approved the design and asked to build).

**Goal:** Translate sections with Claude, OpenAI, Gemini or Ollama, also over MCP.

**Architecture:** One concrete `GenaiProvider` in `paperz-llm` behind the existing `LlmProvider` trait. `paperz-pipeline::config` builds a pipeline for a mode from the `settings` table and a `KeyStore`. `mcp-server` adds user subcommands and the `translate_section` tool.

**Tech Stack:** `genai` 0.7.7, `keyring` 4.2.0, `reqwest` 0.13.

**Spec:** `docs/superpowers/specs/2026-12-14-multi-provider-llm-design.md`

## Global Constraints

- No real LLM calls in tests; `#[ignore]` for the ones that do.
- No `unwrap`/`expect` in library code; clippy with `-D warnings`.
- `genai` types only in `crates/llm/src/gateway.rs`.
- Keys and paper text never in errors or logs.
- `rust-version` 1.88 for `llm`, `agents`, `pipeline`; `core` stays at 1.85.

## Review Focus

- A redirect must not carry the key or the paper to another host: redirects are off.
- A used-up OpenAI quota is a 429 that waiting does not fix: no retries.
- Gemini answers 400, not 401, for a bad key: still reported as an authentication error.
- A key pasted with spaces or a newline: trimmed; inner whitespace is rejected.
- An Ollama URL without a trailing slash: normalized.

## Tasks

- [x] **1. `llm`: `model.rs`, `keys.rs`, `prices.rs`.** `ProviderKind`, `ModelRef` (`FromStr`/`Display` as `kind::name`), `trait KeyStore { get, set, delete }` with `Keychain` and `MemoryKeys`, `cost_usd(kind, model, &Usage) -> Option<f64>`. Unit tests in each file.
- [x] **2. `llm`: `gateway.rs`, `testing.rs`.** `GenaiProvider::new(kind, key: Option<String>, base_url: Option<&str>)`; `FakeServer` behind feature `test-util`. Tests in `tests/gateway.rs`: request shape and usage per provider, 401, 400 bad key, 404, 429 then success, quota, 5xx exhaustion, unreachable, redirect, no leak of key or text.
- [x] **3. `core::settings`, `pipeline::config`, cache key and cost.** `settings::{get, set}`; `config::{model, set_model, ollama_url, set_ollama_url, pipeline_for}`; `Pipeline::model_id() -> String` (`<provider>::<model>`) used for the cache key and `translations.model`. Tests in `pipeline/tests/config.rs` and `tests/pipeline.rs`.
- [x] **4. `mcp-server`: `cli.rs`, `translate_section`, shared write lock, log filter.** Tests for argument parsing, key input, config output without keys, the tool through a fake Ollama, and human edits kept.
- [x] **5. Docs, then fmt, clippy, tests and schema check.**
