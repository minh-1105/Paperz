//! User macro expansion, run on the whole source before parsing.
//!
//! Definitions are read in source order and removed from the text:
//! `\newcommand`, `\renewcommand`, `\providecommand`, `\DeclareRobustCommand`
//! (with `[n]` parameters and an optional `[default]` first argument),
//! `\def`/`\gdef`/`\edef`/`\xdef` with undelimited `#1#2…` parameters, and
//! `\DeclareMathOperator`. Every later use is replaced by its body with the
//! arguments substituted, then expanded again, so macros work in text and in
//! math alike (math placeholders then hold plain LaTeX that KaTeX can render).
//!
//! Not a TeX engine: no grouping scope, no delimited parameters (reported as
//! unsupported), no `\newenvironment`. Verbatim environments and `\verb` are
//! left untouched. Depth, expansion count and output size are capped so a
//! self-referencing macro cannot hang the import.

use std::collections::{BTreeSet, HashMap};

use super::LatexWarning;
use super::acronyms::{self, Acronyms};
use super::scan::{command_name, group, optional, skip_arg_space, skip_star};

const MAX_DEPTH: usize = 32;
const MAX_EXPANSIONS: usize = 200_000;
/// Output may grow to this multiple of the input (plus [`MAX_EXTRA_BYTES`]).
const MAX_GROWTH: usize = 4;
const MAX_EXTRA_BYTES: usize = 1 << 20;

const VERBATIM_ENVS: &[&str] = &["verbatim", "Verbatim", "lstlisting", "minted", "comment"];
const NEWCOMMAND: &[&str] = &[
    "newcommand",
    "renewcommand",
    "providecommand",
    "DeclareRobustCommand",
];
const DEF: &[&str] = &["def", "gdef", "edef", "xdef"];
/// Commands the parser itself interprets; papers' redefinitions of them are ignored
/// so sections, citations and figures keep working.
const PROTECTED: &[&str] = &[
    "begin",
    "end",
    "part",
    "chapter",
    "section",
    "subsection",
    "subsubsection",
    "paragraph",
    "subparagraph",
    "cite",
    "citep",
    "citet",
    "citealp",
    "citeauthor",
    "citeyear",
    "ref",
    "eqref",
    "autoref",
    "cref",
    "Cref",
    "label",
    "caption",
    "footnote",
    "input",
    "include",
    "item",
    "url",
    "href",
    "title",
    "author",
    "includegraphics",
    "bibliography",
    "verb",
    "lstinline",
    "newcommand",
    "renewcommand",
    "providecommand",
    "def",
    "gdef",
    "edef",
    "xdef",
];

#[derive(Debug, Clone)]
struct Macro {
    params: usize,
    /// Default of the optional first argument, for `\newcommand{\x}[2][d]{…}`.
    default: Option<String>,
    body: String,
}

/// The expanded source and what could not be handled.
pub(crate) struct Expanded {
    pub text: String,
    pub warnings: Vec<LatexWarning>,
}

/// Expands the user macros of `source` (comments must already be removed).
pub(crate) fn expand(source: &str) -> Expanded {
    let mut expander = Expander::new(source.len());
    let mut out = String::with_capacity(source.len());
    expander.run(source, 0, &mut out);

    let mut warnings = Vec::new();
    if let Some(name) = expander.limit_hit {
        warnings.push(LatexWarning::MacroExpansionLimit { name });
    }
    if !expander.unsupported.is_empty() {
        warnings.push(LatexWarning::UnsupportedMacros {
            names: expander.unsupported.into_iter().collect(),
        });
    }
    Expanded {
        text: out,
        warnings,
    }
}

/// The macros a source defines, to expand other text with later (see `inplace`).
pub(crate) struct Macros {
    expander: Expander,
}

impl Macros {
    /// Reads every definition in `source` (comments already removed).
    pub(crate) fn collect(source: &str) -> Self {
        let mut expander = Expander::new(source.len());
        let mut sink = String::new();
        expander.run(source, 0, &mut sink);
        // Units are expanded again from the start, so acronyms are at their first use again.
        expander.acronyms.reset_uses();
        Self { expander }
    }

    /// `text` with the collected macros expanded; definitions in it are read and removed.
    pub(crate) fn expand(&mut self, text: &str) -> String {
        self.expander.expansions = 0;
        self.expander.limit_hit = None;
        self.expander.max_len = text
            .len()
            .saturating_mul(MAX_GROWTH)
            .saturating_add(MAX_EXTRA_BYTES);
        let mut out = String::with_capacity(text.len());
        self.expander.run(text, 0, &mut out);
        out
    }
}

struct Expander {
    macros: HashMap<String, Macro>,
    expansions: usize,
    max_len: usize,
    /// The macro being expanded when a limit was reached; expansion stops after it.
    limit_hit: Option<String>,
    unsupported: BTreeSet<String>,
    acronyms: Acronyms,
}

impl Expander {
    fn new(input_len: usize) -> Self {
        Self {
            macros: HashMap::new(),
            expansions: 0,
            max_len: input_len
                .saturating_mul(MAX_GROWTH)
                .saturating_add(MAX_EXTRA_BYTES),
            limit_hit: None,
            unsupported: BTreeSet::new(),
            acronyms: Acronyms::default(),
        }
    }

    fn run(&mut self, s: &str, depth: usize, out: &mut String) {
        let mut i = 0;
        while let Some(rel) = s[i..].find('\\') {
            let at = i + rel;
            out.push_str(&s[i..at]);
            if out.len() > self.max_len && self.limit_hit.is_none() {
                self.limit_hit = Some("(output size)".to_owned());
            }
            i = self.command(s, at, depth, out);
        }
        out.push_str(&s[i..]);
    }

    /// Handles the command at `at` (a `\`); returns where to continue.
    fn command(&mut self, s: &str, at: usize, depth: usize, out: &mut String) -> usize {
        let (name, after) = command_name(s, at + 1);
        let copy = |out: &mut String, end: usize| {
            out.push_str(&s[at..end]);
            end
        };
        match name {
            "begin" => match group(s, after) {
                // The list of the `acronym` package: its definitions are read, it prints nothing.
                Some(g) if g.text(s).trim() == "acronym" => {
                    let inner = optional(s, g.end).map_or(g.end, |o| o.end);
                    let end_tag = "\\end{acronym}";
                    let stop = s[inner..].find(end_tag).map_or(s.len(), |r| inner + r);
                    let mut sink = String::new();
                    self.run(&s[inner..stop], depth + 1, &mut sink);
                    (stop + end_tag.len()).min(s.len())
                }
                Some(g) if VERBATIM_ENVS.contains(&g.text(s).trim()) => {
                    let end_tag = format!("\\end{{{}}}", g.text(s).trim());
                    let end = s[g.end..]
                        .find(&end_tag)
                        .map_or(s.len(), |r| g.end + r + end_tag.len());
                    copy(out, end)
                }
                _ => copy(out, after),
            },
            "verb" | "lstinline" => copy(out, verbatim_end(s, after)),
            n if NEWCOMMAND.contains(&n) => match self.define_newcommand(s, after, n) {
                Some(end) => end,
                None => copy(out, after),
            },
            n if DEF.contains(&n) => match self.define_def(s, after) {
                Some(end) => end,
                None => copy(out, after),
            },
            // Table-column and color definitions carry no content.
            "newcolumntype" => {
                let p = group(s, after).map_or(after, |g| g.end);
                let p = optional(s, p).map_or(p, |g| g.end);
                match group(s, p) {
                    Some(g) => g.end,
                    None => copy(out, after),
                }
            }
            "definecolor" => {
                skip_groups_exact(s, skip_optional(s, after), 3).unwrap_or_else(|| copy(out, after))
            }
            "DeclareMathOperator" => match define_operator(s, after) {
                Some((macro_name, m, end)) => {
                    if !PROTECTED.contains(&macro_name.as_str()) {
                        self.macros.insert(macro_name, m);
                    }
                    end
                }
                None => copy(out, after),
            },
            n if !self.macros.contains_key(n) && acronyms::handles(n) => {
                match self.acronyms.command(s, n, after) {
                    Some((text, end)) => {
                        self.run(&text, depth + 1, out);
                        end
                    }
                    None => copy(out, after),
                }
            }
            n => {
                let Some(m) = self.macros.get(n).cloned() else {
                    return copy(out, after);
                };
                let Some((args, end)) = read_args(s, after, &m) else {
                    return copy(out, after);
                };
                if self.limit_hit.is_some() {
                    return copy(out, end);
                }
                if depth >= MAX_DEPTH || self.expansions >= MAX_EXPANSIONS {
                    self.limit_hit = Some(n.to_owned());
                    return copy(out, end);
                }
                self.expansions += 1;
                let body = substitute(&m.body, &args);
                self.run(&body, depth + 1, out);
                end
            }
        }
    }

    /// `\newcommand{\name}[n][default]{body}` or `\newcommand\name…`; returns the end.
    fn define_newcommand(&mut self, s: &str, after: usize, kind: &str) -> Option<usize> {
        let p = skip_star(s, after);
        let (name, p) = macro_name(s, p)?;
        let (params, p) = match optional(s, p) {
            Some(g) => (
                g.text(s).trim().parse::<usize>().ok().filter(|n| *n <= 9)?,
                g.end,
            ),
            None => (0, p),
        };
        let (default, p) = match optional(s, p) {
            Some(g) if params > 0 => (Some(g.text(s).to_owned()), g.end),
            _ => (None, p),
        };
        let body = group(s, p)?;
        let keep_existing = kind == "providecommand" && self.macros.contains_key(&name);
        if !keep_existing && !PROTECTED.contains(&name.as_str()) {
            self.macros.insert(
                name,
                Macro {
                    params,
                    default,
                    body: body.text(s).to_owned(),
                },
            );
        }
        Some(body.end)
    }

    /// `\def\name#1#2{body}`; delimited parameters are reported and skipped.
    fn define_def(&mut self, s: &str, after: usize) -> Option<usize> {
        let p = skip_arg_space(s, after);
        if !s[p..].starts_with('\\') {
            return None;
        }
        let (name, p) = command_name(s, p + 1);
        let name = name.to_owned();
        let brace = p + s[p..].find('{')?;
        let spec = s[p..brace].trim();
        let body = group(s, brace)?;
        let expected: String = (1..=9)
            .map(|n| format!("#{n}"))
            .take(spec.len() / 2)
            .collect();
        if spec != expected || spec.len() % 2 != 0 {
            self.unsupported.insert(name);
            return Some(body.end);
        }
        if PROTECTED.contains(&name.as_str()) {
            return Some(body.end);
        }
        self.macros.insert(
            name,
            Macro {
                params: spec.len() / 2,
                default: None,
                body: body.text(s).to_owned(),
            },
        );
        Some(body.end)
    }
}

fn skip_optional(s: &str, p: usize) -> usize {
    optional(s, p).map_or(p, |g| g.end)
}

/// The end of exactly `n` `{…}` groups from `p`, or `None` if one is missing.
fn skip_groups_exact(s: &str, mut p: usize, n: usize) -> Option<usize> {
    for _ in 0..n {
        p = group(s, p)?.end;
    }
    Some(p)
}

/// `{\name}` or `\name` at `p`.
fn macro_name(s: &str, p: usize) -> Option<(String, usize)> {
    if let Some(g) = group(s, p) {
        let inner = g.text(s).trim();
        let name = inner.strip_prefix('\\')?;
        let (n, end) = command_name(inner, 1);
        return (end == inner.len() && n == name && !n.is_empty()).then(|| (n.to_owned(), g.end));
    }
    let p = skip_arg_space(s, p);
    if !s[p..].starts_with('\\') {
        return None;
    }
    let (n, end) = command_name(s, p + 1);
    (!n.is_empty()).then(|| (n.to_owned(), end))
}

/// `\DeclareMathOperator{\name}{text}` → `\name` = `\operatorname{text}`.
fn define_operator(s: &str, after: usize) -> Option<(String, Macro, usize)> {
    let starred = s[after..].starts_with('*');
    let (name, p) = macro_name(s, skip_star(s, after))?;
    let body = group(s, p)?;
    let star = if starred { "*" } else { "" };
    Some((
        name,
        Macro {
            params: 0,
            default: None,
            body: format!("\\operatorname{star}{{{}}}", body.text(s)),
        },
        body.end,
    ))
}

/// Reads the arguments of a use of `m` starting at `pos`.
fn read_args(s: &str, pos: usize, m: &Macro) -> Option<(Vec<String>, usize)> {
    let mut args = Vec::with_capacity(m.params);
    let mut p = pos;
    let mut mandatory = m.params;
    if let Some(default) = &m.default {
        match optional(s, p) {
            Some(g) => {
                args.push(g.text(s).to_owned());
                p = g.end;
            }
            None => args.push(default.clone()),
        }
        mandatory -= 1;
    }
    for _ in 0..mandatory {
        let (arg, end) = read_arg(s, p)?;
        args.push(arg);
        p = end;
    }
    Some((args, p))
}

/// One undelimited argument: a `{group}`, a `\command` or a single character.
fn read_arg(s: &str, pos: usize) -> Option<(String, usize)> {
    if let Some(g) = group(s, pos) {
        return Some((g.text(s).to_owned(), g.end));
    }
    let p = skip_arg_space(s, pos);
    let c = s[p..].chars().next()?;
    if c == '}' {
        return None;
    }
    if c == '\\' {
        let (_, end) = command_name(s, p + 1);
        return Some((s[p..end].to_owned(), end));
    }
    Some((c.to_string(), p + c.len_utf8()))
}

/// Replaces `#1`…`#9` with `args` and `##` with `#`.
fn substitute(body: &str, args: &[String]) -> String {
    let mut out = String::with_capacity(body.len());
    let mut chars = body.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '#' {
            out.push(c);
            continue;
        }
        match chars.peek().copied() {
            Some('#') => {
                chars.next();
                out.push('#');
            }
            Some(d @ '1'..='9') => {
                chars.next();
                let index = (d as usize) - ('1' as usize);
                if let Some(arg) = args.get(index) {
                    out.push_str(arg);
                }
            }
            _ => out.push('#'),
        }
    }
    out
}

/// End of `\verb|…|`, `\verb*|…|` or `\lstinline{…}`/`\lstinline[opts]|…|` content.
fn verbatim_end(s: &str, after: usize) -> usize {
    let mut p = skip_star(s, after);
    if let Some(g) = optional(s, p) {
        p = g.end;
    }
    if let Some(g) = group(s, p).filter(|g| g.start == p + 1) {
        return g.end;
    }
    let Some(delim) = s[p..].chars().next() else {
        return p;
    };
    let start = p + delim.len_utf8();
    s[start..]
        .find(delim)
        .map_or(s.len(), |r| start + r + delim.len_utf8())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(s: &str) -> String {
        expand(s).text
    }

    #[test]
    fn expands_macros_with_and_without_arguments() {
        let src =
            r"\newcommand{\R}{\mathbb{R}}\newcommand\ve[1]{\mathbf{#1}}$x\in\R^n$, $\ve{x}+\ve y$";
        assert_eq!(run(src), r"$x\in\mathbb{R}^n$, $\mathbf{x}+\mathbf{y}$");
    }

    #[test]
    fn optional_first_argument_and_defaults() {
        let src = r"\newcommand{\pair}[2][a]{(#1,#2)}\pair{b} \pair[c]{d}";
        assert_eq!(run(src), "(a,b) (c,d)");
    }

    #[test]
    fn def_with_parameters_and_nested_macros() {
        let src = r"\def\ours{FastAttn}\def\bold#1{\textbf{#1}}\bold{\ours} and \ours.";
        assert_eq!(run(src), r"\textbf{FastAttn} and FastAttn.");
    }

    #[test]
    fn definitions_apply_from_where_they_appear() {
        let src =
            r"\x \newcommand{\x}{one} \x \renewcommand{\x}{two} \x \providecommand{\x}{three} \x";
        assert_eq!(run(src), r"\x  one  two  two");
    }

    #[test]
    fn declare_math_operator() {
        let src = r"\DeclareMathOperator*{\argmax}{arg\,max}$\argmax_x f$";
        assert_eq!(run(src), r"$\operatorname*{arg\,max}_x f$");
    }

    #[test]
    fn verbatim_is_untouched() {
        let src = "\\newcommand{\\x}{X}\\verb|\\x| \\begin{verbatim}\\x\\end{verbatim} \\x";
        assert_eq!(
            run(src),
            "\\verb|\\x| \\begin{verbatim}\\x\\end{verbatim} X"
        );
    }

    #[test]
    fn delimited_def_is_reported_and_dropped() {
        let out = expand(r"\def\foo#1.{x#1}\foo a.");
        assert_eq!(out.text, r"\foo a.");
        assert_eq!(
            out.warnings,
            [LatexWarning::UnsupportedMacros {
                names: vec!["foo".into()]
            }]
        );
    }

    #[test]
    fn recursion_is_capped() {
        let out = expand(r"\def\a{\a}\a rest");
        assert!(out.text.ends_with("rest"));
        assert_eq!(
            out.warnings,
            [LatexWarning::MacroExpansionLimit { name: "a".into() }]
        );
        // 40 levels of doubling: 2^40 copies if nothing stopped it.
        let mut src = String::from(r"\def\mA{xxxxxxxx}");
        for level in 1..40 {
            let (prev, cur) = (name(level - 1), name(level));
            src.push_str(&format!(r"\def\{cur}{{\{prev}\{prev}}}"));
        }
        src.push_str(&format!(r"\{}", name(39)));
        let bomb = expand(&src);
        assert!(bomb.text.len() < 3 * MAX_EXTRA_BYTES, "{}", bomb.text.len());
        assert!(matches!(
            bomb.warnings[..],
            [LatexWarning::MacroExpansionLimit { .. }]
        ));
    }

    /// Letter-only macro names: mA, mB, … mZ, mAA, mAB…
    fn name(n: usize) -> String {
        let letter = |i: usize| char::from(b'A' + u8::try_from(i % 26).unwrap_or(0));
        if n < 26 {
            format!("m{}", letter(n))
        } else {
            format!("mA{}", letter(n - 26))
        }
    }

    #[test]
    fn protected_commands_cannot_be_redefined() {
        assert_eq!(
            run(r"\renewcommand{\cite}[1]{[#1]}\def\section#1{X}\cite{a} \section{B}"),
            r"\cite{a} \section{B}"
        );
    }

    #[test]
    fn def_with_space_before_body() {
        assert_eq!(run(r"\def\foo {bar}\foo"), "bar");
    }

    #[test]
    fn missing_arguments_leave_the_use_as_is() {
        assert_eq!(run(r"\newcommand{\f}[1]{<#1>}\f"), r"\f");
        assert_eq!(run(r"\newcommand{\f}[1]{<#1>}{\f}"), r"{\f}");
    }

    #[test]
    fn column_and_color_definitions_are_consumed() {
        assert_eq!(
            run(r"\newcolumntype{x}[1]{>{\centering}p{#1pt}}\definecolor{c}{rgb}{0,0,1}A"),
            "A"
        );
    }

    #[test]
    fn substitute_handles_hash_escapes() {
        assert_eq!(substitute("a##b#1#3", &["X".into()]), "a#bX");
    }
}
