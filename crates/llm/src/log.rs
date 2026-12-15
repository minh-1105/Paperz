//! Which log targets a binary may print.
//!
//! `genai` and the HTTP crates under it log request and response bodies (paper text) and
//! headers (API keys) at trace level. Every binary that uses [`crate::GenaiProvider`] filters
//! them out, whatever `RUST_LOG` says.

/// Crates whose logs can contain API keys, requests or answers.
pub const SILENCED: [&str; 5] = ["genai", "h2", "hyper", "hyper_util", "reqwest"];

/// Whether an event from `target` (a module path such as `genai::webc`) may be logged.
pub fn may_log(target: &str) -> bool {
    !SILENCED.contains(&target.split("::").next().unwrap_or(target))
}

#[cfg(test)]
mod tests {
    use super::may_log;

    #[test]
    fn crates_that_see_keys_and_papers_never_log() {
        assert!(!may_log("genai"));
        assert!(!may_log("genai::webc::web_client"));
        assert!(!may_log("h2::codec"));
        assert!(!may_log("hyper_util::client"));
        assert!(may_log("paperz_llm::gateway"));
        assert!(may_log("mcp_server"));
    }
}
