//! The engine's command line. The flags differ between MiKTeX and TeX Live, but the
//! effect is the same: no prompts, SyncTeX on, output in the build folder, errors as
//! `file:line:`, no shell escape, and log lines long enough not to wrap.

use std::ffi::OsString;
use std::path::Path;

use super::discover::Distribution;

/// Log line width asked of the engine, so messages are not wrapped mid-path.
const MAX_PRINT_LINE: &str = "10000";

/// Arguments for one engine pass over `main` (relative to the project folder, the cwd).
/// Each path is its own argument; nothing goes through a shell.
pub fn engine_args(dist: Distribution, out_dir: &Path, main: &Path) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec!["-interaction=nonstopmode".into(), "-synctex=1".into()];
    match dist {
        Distribution::Miktex => {
            args.push("-c-style-errors".into());
            args.push("-disable-write18".into());
            args.push(format!("-max-print-line={MAX_PRINT_LINE}").into());
        }
        Distribution::TexLive => {
            args.push("-file-line-error".into());
            args.push("-no-shell-escape".into());
        }
    }
    let mut out = OsString::from("-output-directory=");
    out.push(out_dir);
    args.push(out);
    args.push(main.as_os_str().to_owned());
    args
}

/// Environment for the engine: TeX Live reads the log width from `max_print_line`.
pub fn engine_env(dist: Distribution) -> Vec<(OsString, OsString)> {
    match dist {
        Distribution::Miktex => Vec::new(),
        Distribution::TexLive => vec![("max_print_line".into(), MAX_PRINT_LINE.into())],
    }
}
