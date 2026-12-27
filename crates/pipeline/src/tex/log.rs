//! Reads a TeX `.log` into the messages the user sees, and tells whether another engine
//! pass is needed.
//!
//! The engine runs with file:line errors on and log lines long enough not to wrap
//! ([`super::args`]), so most errors are one `file:line: message` line. The rest are
//! recognised by their usual first words:
//! - `! message` errors (some errors keep this form), line from the `l.N` that follows;
//! - `LaTeX Warning: …` and `Package <p> Warning: …` (with `(<p>)` continuation lines);
//! - `Overfull` / `Underfull` boxes `at lines N--M`, as information.
//!
//! A `file:line: ignored error: message` line is an error TeX itself let pass: the run goes
//! on and writes the PDF, so it is a warning, not a failed compile.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// How serious a message is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
    Info,
}

/// One message from the log. `file` is as TeX wrote it (often `./main.tex`, or the bare
/// file name on MiKTeX); `line` is the line in that file when the log gives one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LogMessage {
    pub severity: Severity,
    pub file: Option<String>,
    pub line: Option<u32>,
    pub message: String,
}

/// What TeX puts before an error it let pass.
const IGNORED_ERROR: &str = "ignored error: ";

/// How many lines after a `! error` to look for its `l.N` line.
const LINE_LOOKAHEAD: usize = 10;

/// The messages of a log, in order, with exact duplicates dropped.
pub fn parse_log(log: &str) -> Vec<LogMessage> {
    let lines: Vec<&str> = log.lines().collect();
    let mut out: Vec<LogMessage> = Vec::new();
    let push = |m: LogMessage, out: &mut Vec<LogMessage>| {
        if !out.contains(&m) {
            out.push(m);
        }
    };

    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        if let Some(m) = file_line_error(line) {
            push(m, &mut out);
        } else if let Some(text) = line.strip_prefix("! ") {
            let already = out
                .iter()
                .any(|m| m.severity == Severity::Error && m.file.is_some() && m.message == text);
            if !already {
                let line_no = lines
                    .iter()
                    .skip(i + 1)
                    .take(LINE_LOOKAHEAD)
                    .find_map(|l| tex_line_number(l));
                push(
                    LogMessage {
                        severity: Severity::Error,
                        file: None,
                        line: line_no,
                        message: text.trim_end().to_owned(),
                    },
                    &mut out,
                );
            }
        } else if let Some(text) = line.strip_prefix("LaTeX Warning: ") {
            let (message, line_no) = split_input_line(text.trim_end());
            push(
                LogMessage {
                    severity: Severity::Warning,
                    file: None,
                    line: line_no,
                    message,
                },
                &mut out,
            );
        } else if let Some((package, first)) = package_warning(line) {
            let marker = format!("({package})");
            let mut text = first.trim_end().to_owned();
            while let Some(next) = lines.get(i + 1).and_then(|l| l.strip_prefix(&marker)) {
                text.push(' ');
                text.push_str(next.trim());
                i += 1;
            }
            let (message, line_no) = split_input_line(&text);
            push(
                LogMessage {
                    severity: Severity::Warning,
                    file: None,
                    line: line_no,
                    message: format!("{package}: {message}"),
                },
                &mut out,
            );
        } else if let Some(line_no) = bad_box_line(line) {
            push(
                LogMessage {
                    severity: Severity::Info,
                    file: None,
                    line: Some(line_no),
                    message: line.trim_end().to_owned(),
                },
                &mut out,
            );
        }
        i += 1;
    }
    out
}

/// Whether the log asks for another engine pass (labels, references, outlines changed).
/// A request to run Biber is not one: the runner handles Biber itself.
pub fn needs_rerun(log: &str) -> bool {
    log.contains("Rerun to get")
        || log.contains("Label(s) may have changed")
        || log.contains("Please rerun LaTeX")
        || log
            .lines()
            .any(|l| l.starts_with("(rerunfilecheck)") && l.contains("Rerun"))
}

/// `file:line: message`. The file must not start with a space and must have an
/// extension; a drive letter (`C:\…`) is skipped because no digits follow its colon.
fn file_line_error(line: &str) -> Option<LogMessage> {
    if line.starts_with(char::is_whitespace) {
        return None;
    }
    for (idx, _) in line.match_indices(':') {
        let file = &line[..idx];
        let rest = &line[idx + 1..];
        let digits = rest.chars().take_while(char::is_ascii_digit).count();
        if digits == 0 {
            continue;
        }
        let Some(message) = rest[digits..].strip_prefix(": ") else {
            continue;
        };
        let has_extension = file
            .rsplit(['/', '\\'])
            .next()
            .is_some_and(|name| name.contains('.'));
        if file.is_empty() || !has_extension {
            return None;
        }
        let (severity, message) = match message.strip_prefix(IGNORED_ERROR) {
            Some(message) => (Severity::Warning, message),
            None => (Severity::Error, message),
        };
        return Some(LogMessage {
            severity,
            file: Some(file.to_owned()),
            line: rest[..digits].parse().ok(),
            message: message.trim().to_owned(),
        });
    }
    None
}

/// The `N` of TeX's `l.N …` context line.
fn tex_line_number(line: &str) -> Option<u32> {
    let rest = line.strip_prefix("l.")?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// `Package <p> Warning: text` → (`p`, `text`).
fn package_warning(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix("Package ")?;
    let (package, text) = rest.split_once(" Warning: ")?;
    (!package.is_empty() && !package.contains(' ')).then_some((package, text))
}

/// Removes ` on input line N` before the final full stop and returns N.
fn split_input_line(text: &str) -> (String, Option<u32>) {
    const MARK: &str = " on input line ";
    if let Some(pos) = text.rfind(MARK) {
        let after = &text[pos + MARK.len()..];
        let digits: String = after.chars().take_while(char::is_ascii_digit).collect();
        if let Ok(n) = digits.parse::<u32>() {
            let tail = &after[digits.len()..];
            return (format!("{}{}", &text[..pos], tail), Some(n));
        }
    }
    (text.to_owned(), None)
}

/// The first line of an over- or underfull box `at lines N--M` (or `at line N`).
fn bad_box_line(line: &str) -> Option<u32> {
    if !(line.starts_with("Overfull \\") || line.starts_with("Underfull \\")) {
        return None;
    }
    let rest = line
        .split_once(" at lines ")
        .or_else(|| line.split_once(" at line "))?
        .1;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}
