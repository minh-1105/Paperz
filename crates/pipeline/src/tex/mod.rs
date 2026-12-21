//! LaTeX projects: compile them with the TeX installed on the machine, and give them the
//! fonts they need (workspace spec `docs/superpowers/specs/2026-12-15-workspace-and-latex-design.md`).
//!
//! This lives in `paperz-pipeline`, not `paperz-core`, because killing a compile's whole
//! process tree needs `process-wrap`, which needs Rust 1.88 (`core` stays at 1.85).
//! Nothing here uses the network: only local files and local processes.

pub mod args;
pub mod bisect;
pub mod compat;
pub mod compile;
pub mod config;
pub mod discover;
pub mod fonts;
pub mod guard;
pub mod log;
pub mod synctex;

pub use discover::{Distribution, Engine, TexInstall};

/// Keeps a child of the GUI app from opening a console window on Windows.
fn hide_console(cmd: &mut tokio::process::Command) {
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = cmd;
}
