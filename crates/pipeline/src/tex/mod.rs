//! LaTeX projects: compile them with the TeX installed on the machine, and give them the
//! fonts they need (workspace spec `docs/superpowers/specs/2026-12-15-workspace-and-latex-design.md`).
//!
//! This lives in `paperz-pipeline`, not `paperz-core`, because killing a compile's whole
//! process tree needs `process-wrap`, which needs Rust 1.88 (`core` stays at 1.85).
//! Nothing here uses the network: only local files and local processes.

pub mod fonts;
