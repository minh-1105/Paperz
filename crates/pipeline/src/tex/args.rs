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
        Distribution::TexLive | Distribution::Tectonic => {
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
        Distribution::Miktex | Distribution::Tectonic => Vec::new(),
        Distribution::TexLive => vec![("max_print_line".into(), MAX_PRINT_LINE.into())],
    }
}

/// Arguments for one Tectonic run over `main` (relative to the project folder, the cwd):
/// untrusted input (no shell escape), log and SyncTeX data kept, output in `out_dir`.
/// `single_pass` runs the TeX engine once, without BibTeX or reruns.
pub fn tectonic_args(out_dir: &Path, main: &Path, single_pass: bool) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec![
        "--untrusted".into(),
        "--keep-logs".into(),
        "--keep-intermediates".into(),
        "--synctex".into(),
        "--chatter".into(),
        "minimal".into(),
        "--color".into(),
        "never".into(),
    ];
    if single_pass {
        args.push("--pass".into());
        args.push("tex".into());
    }
    args.push("--outdir".into());
    args.push(out_dir.as_os_str().to_owned());
    args.push(main.as_os_str().to_owned());
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tectonic_runs_untrusted_and_keeps_its_log() {
        let args = tectonic_args(Path::new("out"), Path::new("main.tex"), false);
        let args: Vec<&str> = args.iter().filter_map(|a| a.to_str()).collect();
        assert!(args.contains(&"--untrusted") && args.contains(&"--keep-logs"));
        assert!(!args.contains(&"--pass"));
        assert_eq!(args[args.len() - 3..], ["--outdir", "out", "main.tex"]);
        let single = tectonic_args(Path::new("out"), Path::new("main.tex"), true);
        let single: Vec<&str> = single.iter().filter_map(|a| a.to_str()).collect();
        assert!(single.windows(2).any(|w| w == ["--pass", "tex"]));
    }
}
