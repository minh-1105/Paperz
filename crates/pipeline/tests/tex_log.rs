//! Reading TeX logs into messages (`paperz_pipeline::tex::log`).
//!
//! The `miktex-*`, `rerun` and `clean` fixtures were recorded with MiKTeX 25.12 pdfLaTeX
//! (`-c-style-errors -max-print-line=10000`), with the user's paths replaced. The
//! `texlive-*` fixtures are written by hand in TeX Live's log format (`-file-line-error`,
//! `max_print_line=10000`): the same `file:line:` and warning lines, with `./` paths.

use paperz_pipeline::tex::log::{LogMessage, Severity, needs_rerun, parse_log};

fn fixture(name: &str) -> String {
    let path = format!(
        "{}/tests/data/tex-logs/{name}.log",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn msg(severity: Severity, file: Option<&str>, line: Option<u32>, message: &str) -> LogMessage {
    LogMessage {
        severity,
        file: file.map(str::to_owned),
        line,
        message: message.to_owned(),
    }
}

use Severity::{Error, Info, Warning};

#[test]
fn miktex_undefined_control_sequence() {
    let log = fixture("miktex-undefined-cs");
    assert_eq!(
        parse_log(&log),
        vec![msg(
            Error,
            Some("undefined-cs.tex"),
            Some(4),
            "Undefined control sequence."
        )]
    );
    assert!(!needs_rerun(&log));
}

#[test]
fn miktex_missing_package() {
    let log = fixture("miktex-missing-sty");
    assert_eq!(
        parse_log(&log),
        vec![
            msg(
                Error,
                None,
                Some(4),
                "LaTeX Error: File `nosuch.sty' not found."
            ),
            msg(Error, Some("missing-sty.tex"), Some(4), "Emergency stop."),
            msg(
                Error,
                Some("missing-sty.tex"),
                Some(4),
                "==> Fatal error occurred, no output PDF file produced!"
            ),
        ]
    );
}

#[test]
fn miktex_citation_and_reference_warnings() {
    let log = fixture("miktex-citation");
    assert_eq!(
        parse_log(&log),
        vec![
            msg(
                Warning,
                None,
                Some(3),
                "Citation `knuth84' on page 1 undefined."
            ),
            msg(
                Warning,
                None,
                Some(3),
                "Reference `sec:x' on page 1 undefined."
            ),
            msg(Warning, None, None, "There were undefined references."),
            msg(
                Warning,
                None,
                None,
                "Label(s) may have changed. Rerun to get cross-references right."
            ),
        ]
    );
    assert!(needs_rerun(&log));
}

#[test]
fn tex_live_errors_in_included_file_reported_once() {
    let log = fixture("texlive-undefined-cs");
    assert_eq!(
        parse_log(&log),
        vec![
            msg(
                Error,
                Some("./sections/intro.tex"),
                Some(7),
                "Undefined control sequence."
            ),
            msg(
                Error,
                Some("./main.tex"),
                Some(12),
                "Undefined control sequence."
            ),
        ]
    );
}

#[test]
fn tex_live_package_warnings_and_boxes() {
    let log = fixture("texlive-overfull");
    assert_eq!(
        parse_log(&log),
        vec![
            msg(
                Warning,
                None,
                Some(9),
                "natbib: Citation `knuth84' on page 1 undefined."
            ),
            msg(
                Warning,
                None,
                Some(14),
                "hyperref: Token not allowed in a PDF string (Unicode): removing `math shift'."
            ),
            msg(
                Info,
                None,
                Some(20),
                "Overfull \\hbox (12.34pt too wide) in paragraph at lines 20--23"
            ),
            msg(
                Info,
                None,
                Some(30),
                "Underfull \\hbox (badness 10000) in paragraph at lines 30--30"
            ),
            msg(Warning, None, None, "There were undefined references."),
        ]
    );
    assert!(!needs_rerun(&log));
}

#[test]
fn rerun_requested() {
    assert!(needs_rerun(&fixture("rerun")));
    assert!(needs_rerun(
        "Package rerunfilecheck Warning: File `main.out' has changed.\n(rerunfilecheck)                Rerun to get outlines right\n"
    ));
    assert!(needs_rerun("LaTeX Warning: Please rerun LaTeX.\n"));
}

#[test]
fn biber_request_is_not_an_engine_rerun() {
    assert!(!needs_rerun(
        "Package biblatex Warning: Please (re)run Biber on the file:\n(biblatex)                main\n(biblatex)                and rerun LaTeX afterwards.\n"
    ));
}

#[test]
fn clean_log_has_nothing() {
    let log = fixture("clean");
    assert_eq!(parse_log(&log), Vec::new());
    assert!(!needs_rerun(&log));
}

#[test]
fn bang_error_without_file_line_form() {
    let log = "! Missing $ inserted.\n<inserted text> \n                $\nl.9 a_b\n";
    assert_eq!(
        parse_log(log),
        vec![msg(Error, None, Some(9), "Missing $ inserted.")]
    );
}

#[test]
fn windows_path_in_file_line_error() {
    let log = "C:\\Users\\Tú\\Luận văn\\main.tex:5: Undefined control sequence.\n";
    assert_eq!(
        parse_log(log),
        vec![msg(
            Error,
            Some("C:\\Users\\Tú\\Luận văn\\main.tex"),
            Some(5),
            "Undefined control sequence."
        )]
    );
}

/// An error TeX itself let pass (`ignored error:`, here from `\vsplit` in a page with
/// infinitely shrinkable glue, as MiKTeX pdfLaTeX writes it): the run goes on, exits 0 and
/// writes the PDF, so it is shown as a warning and does not fail the compile.
#[test]
fn an_error_tex_ignored_is_a_warning() {
    let log = "[124] [125] [126]\n\
        main.tex:4969: ignored error: Infinite glue shrinkage found in box being split [127] [128]\n\
        ./other.tex:12: ignored error: Infinite glue shrinkage found in box being split\n\
        main.tex:20: Undefined control sequence.\n";
    assert_eq!(
        parse_log(log),
        vec![
            msg(
                Warning,
                Some("main.tex"),
                Some(4969),
                "Infinite glue shrinkage found in box being split [127] [128]"
            ),
            msg(
                Warning,
                Some("./other.tex"),
                Some(12),
                "Infinite glue shrinkage found in box being split"
            ),
            msg(
                Error,
                Some("main.tex"),
                Some(20),
                "Undefined control sequence."
            ),
        ]
    );
}
