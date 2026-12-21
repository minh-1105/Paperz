//! Inline LaTeX → translatable text with placeholders.
//!
//! Math, citations, refs, URLs and inline code become placeholders (when an allocator
//! is given) or are kept as raw source (plain mode, for titles and table cells).
//! Formatting is dropped and footnotes are collected separately. User macros are
//! already expanded (see `macros`); common style-file abbreviations (`\eg`) are not
//! and get built-in expansions here.

use std::collections::BTreeSet;

use super::scan::{
    command_name, delimited, find_unescaped, group, optional, skip_groups, skip_optionals,
    skip_star,
};
use crate::placeholder::{self, PlaceholderAllocator, style};
use crate::schema::PlaceholderKind;

const CITE: &[&str] = &[
    "cite",
    "citep",
    "citet",
    "citealp",
    "citealt",
    "citeauthor",
    "citeyear",
    "citeyearpar",
    "parencite",
    "textcite",
    "autocite",
    "footcite",
    "Cite",
    "Citep",
    "Citet",
    "citenum",
    "supercite",
    "fullcite",
    "newcite",
    // apacite
    "citeA",
    "citeNP",
    "citeauthorNP",
    "citeyearNP",
    "shortcite",
    "shortciteA",
    "shortciteNP",
    "fullciteA",
    "fullciteNP",
];
const REF: &[&str] = &[
    "ref", "eqref", "autoref", "cref", "Cref", "pageref", "nameref", "vref", "Autoref",
];
const CODE: &[&str] = &["texttt", "code", "path"];
/// Formatting commands whose (last) argument is kept as text.
const KEEP_ARG: &[&str] = &[
    "textbf",
    "textit",
    "emph",
    "textsc",
    "textrm",
    "textsf",
    "textup",
    "textmd",
    "textnormal",
    "textsl",
    "underline",
    "uline",
    "mbox",
    "makebox",
    "fbox",
    "text",
    "hbox",
    "smash",
    "textsuperscript",
    "textsubscript",
    "mathrm",
    "makecell",
    "shortstack",
    "caption",
    "num",
];
/// Commands dropped together with their optional args and one `{…}` argument.
const DROP_ONE: &[&str] = &[
    "label",
    "thanks",
    "index",
    "nocite",
    "vspace",
    "hspace",
    "phantom",
    "hphantom",
    "vphantom",
    "includegraphics",
    "bibliographystyle",
    "pagestyle",
    "thispagestyle",
    "color",
    "cline",
    "begin",
    "end",
    "linewidth",
    "hyperlink",
    "hypertarget",
    "fontfamily",
    "fontseries",
    "fontshape",
    "APACinsertmetastar",
    "PrintBackRefs",
];
/// Commands dropped with no argument.
const DROP_BARE: &[&str] = &[
    "noindent",
    "centering",
    "raggedright",
    "raggedleft",
    "small",
    "footnotesize",
    "scriptsize",
    "tiny",
    "normalsize",
    "large",
    "Large",
    "LARGE",
    "huge",
    "Huge",
    "bf",
    "it",
    "em",
    "rm",
    "sf",
    "tt",
    "sc",
    "bfseries",
    "itshape",
    "ttfamily",
    "sffamily",
    "rmfamily",
    "scshape",
    "upshape",
    "mdseries",
    "normalfont",
    "ignorespaces",
    "xspace",
    "hline",
    "toprule",
    "midrule",
    "bottomrule",
    "addlinespace",
    "maketitle",
    "protect",
    "relax",
    "footnotemark",
    "selectfont",
    "hfill",
    "vfill",
    "medskip",
    "smallskip",
    "bigskip",
    "strut",
    "nobreak",
    "unskip",
    "BCBL",
    "BCBT",
];
/// Commands that become a space.
const SPACE: &[&str] = &[
    " ",
    "\n",
    "\r",
    "\t",
    ",",
    ";",
    ":",
    ">",
    "\\",
    "quad",
    "qquad",
    "enspace",
    "thinspace",
    "newline",
    "linebreak",
    "par",
    "item",
    "and",
    "And",
    "AND",
    "enskip",
];
/// Abbreviation macros that papers usually take from a style file (e.g. `cvpr.sty`
/// defines `\eg`). Used only when the paper does not define the macro itself.
const ABBREVIATIONS: &[(&str, &str)] = &[
    ("eg", "e.g."),
    ("Eg", "E.g."),
    ("ie", "i.e."),
    ("Ie", "I.e."),
    ("etal", "et al."),
    ("cf", "cf."),
    ("Cf", "Cf."),
    ("vs", "vs."),
    ("wrt", "w.r.t."),
    ("etc", "etc."),
    ("aka", "a.k.a."),
    ("onedot", "."),
];
const SYMBOLS: &[(&str, &str)] = &[
    ("%", "%"),
    ("&", "&"),
    ("_", "_"),
    ("#", "#"),
    ("$", "$"),
    ("{", "{"),
    ("}", "}"),
    ("ldots", "…"),
    ("dots", "…"),
    ("textellipsis", "…"),
    ("LaTeX", "LaTeX"),
    ("TeX", "TeX"),
    ("textendash", "–"),
    ("textemdash", "—"),
    ("textbackslash", "\\"),
    ("textasciitilde", "~"),
    ("textregistered", "®"),
    ("texttrademark", "™"),
    ("copyright", "©"),
    ("textdegree", "°"),
    ("S", "§"),
    ("P", "¶"),
    ("ss", "ß"),
    ("o", "ø"),
    ("O", "Ø"),
    ("ae", "æ"),
    ("AE", "Æ"),
    ("oe", "œ"),
    ("OE", "Œ"),
    ("aa", "å"),
    ("AA", "Å"),
    ("l", "ł"),
    ("L", "Ł"),
    ("i", "ı"),
    // apacite bibliographies
    ("BBA", "&"),
    ("BPBI", "."),
    ("BBOQ", "“"),
    ("BBCQ", "”"),
];

/// Converts inline LaTeX. `out` receives the text, footnotes are collected in `notes`.
pub(crate) struct Inline<'a> {
    alloc: Option<&'a mut PlaceholderAllocator>,
    unknown: &'a mut BTreeSet<String>,
    out: String,
    notes: Vec<String>,
    capture: Option<Capture>,
}

/// Commands dropped from the text that must survive when the source is rewritten in
/// place (see `inplace`): anchors and spacing a translation cannot carry.
const KEPT: &[&str] = &["label", "index", "nocite", "vspace", "noindent"];

/// What converting kept aside for rewriting the source in place.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Capture {
    /// The TeX each placeholder token stands for, in the order of the tokens in the text
    /// (`$x$`, `\cite{a}`, `\url{…}`, `\texttt{…}`).
    pub raws: Vec<String>,
    /// Dropped commands to keep (see [`KEPT`]): `true` when no text came before them.
    pub kept: Vec<(bool, String)>,
    /// Footnotes: the command with its optional arguments (`\footnote[2]`), and the
    /// argument's TeX.
    pub footnotes: Vec<(String, String)>,
}

/// Result of converting one piece of inline LaTeX.
pub(crate) struct InlineText {
    pub text: String,
    pub footnotes: Vec<String>,
}

impl<'a> Inline<'a> {
    pub fn new(
        alloc: Option<&'a mut PlaceholderAllocator>,
        unknown: &'a mut BTreeSet<String>,
    ) -> Self {
        Self {
            alloc,
            unknown,
            out: String::new(),
            notes: Vec::new(),
            capture: None,
        }
    }

    /// Also records what [`Capture`] holds; see [`Inline::convert_captured`].
    pub fn capturing(mut self) -> Self {
        self.capture = Some(Capture::default());
        self
    }

    /// Like [`Inline::convert`], with what was captured (empty unless [`Inline::capturing`]).
    pub fn convert_captured(mut self, s: &str) -> (InlineText, Capture) {
        self.run(s);
        let capture = self.capture.take().unwrap_or_default();
        (
            InlineText {
                text: tidy(&self.out),
                footnotes: self.notes,
            },
            capture,
        )
    }

    fn keep(&mut self, raw: &str) {
        let leading = self.out.trim().is_empty();
        if let Some(capture) = self.capture.as_mut() {
            capture.kept.push((leading, raw.to_owned()));
        }
    }

    pub fn convert(mut self, s: &str) -> InlineText {
        self.run(s);
        InlineText {
            text: tidy(&self.out),
            footnotes: self.notes,
        }
    }

    fn run(&mut self, s: &str) {
        let mut i = 0;
        while i < s.len() {
            let rest = &s[i..];
            let Some(c) = rest.chars().next() else { break };
            i = match c {
                '\\' => self.command(s, i),
                '$' => self.dollar_math(s, i),
                '{' | '}' => i + 1,
                '~' => {
                    self.out.push(' ');
                    i + 1
                }
                '`' if rest.starts_with("``") => {
                    self.out.push('“');
                    i + 2
                }
                '`' => {
                    self.out.push('‘');
                    i + 1
                }
                '\'' if rest.starts_with("''") => {
                    self.out.push('”');
                    i + 2
                }
                '-' if rest.starts_with("---") => {
                    self.out.push('—');
                    i + 3
                }
                '-' if rest.starts_with("--") => {
                    self.out.push('–');
                    i + 2
                }
                c if c.is_whitespace() => {
                    self.out.push(' ');
                    i + c.len_utf8()
                }
                c => {
                    self.out.push(c);
                    i + c.len_utf8()
                }
            };
        }
    }

    /// A placeholder for `value`; `raw` is written instead in plain mode, `full` is the
    /// whole command, recorded when capturing.
    fn placeholder(&mut self, kind: PlaceholderKind, value: &str, raw: &str, full: &str) {
        match self.alloc.as_deref_mut() {
            Some(alloc) => {
                let token = alloc.insert(kind, value.trim());
                self.out.push(' ');
                self.out.push_str(&token);
                self.out.push(' ');
                if let Some(capture) = self.capture.as_mut() {
                    capture.raws.push(full.to_owned());
                }
            }
            None => self.out.push_str(raw),
        }
    }

    fn math(&mut self, inner: &str, raw: &str) {
        self.placeholder(PlaceholderKind::MathInline, inner, raw, raw);
    }

    /// `$…$` or `$$…$$` at `i`.
    fn dollar_math(&mut self, s: &str, i: usize) -> usize {
        let delim = if s[i..].starts_with("$$") { "$$" } else { "$" };
        let start = i + delim.len();
        match find_unescaped(s, start, delim) {
            Some(stop) => {
                let end = stop + delim.len();
                self.math(&s[start..stop], &s[i..end]);
                end
            }
            None => {
                self.out.push('$');
                i + 1
            }
        }
    }

    /// A command at `i` (pointing at the backslash). Returns the position after it.
    fn command(&mut self, s: &str, i: usize) -> usize {
        let (name, after) = command_name(s, i + 1);
        let name = name.to_owned();
        let name = name.as_str();

        if let Some((_, sym)) = SYMBOLS.iter().find(|(n, _)| *n == name) {
            self.out.push_str(sym);
            return if name.chars().all(|c| c.is_ascii_alphabetic()) {
                skip_empty_group(s, after)
            } else {
                after
            };
        }
        if SPACE.contains(&name) {
            self.out.push(' ');
            let after = skip_star(s, after);
            return if name == "\\" {
                optional(s, after).map_or(after, |g| g.end)
            } else {
                after
            };
        }
        if let Some(end) = self.accent(s, name, after) {
            return end;
        }
        if matches!(name, "hskip" | "vskip" | "kern" | "hglue" | "vglue") {
            if name != "kern" {
                self.out.push(' ');
            }
            return skip_glue(s, after);
        }
        match name {
            "" | "!" | "-" | "/" | "@" => after,
            "(" => self.delimited_math(s, i, after, "\\)"),
            "[" => self.delimited_math(s, i, after, "\\]"),
            "ensuremath" => match group(s, after) {
                Some(g) => {
                    self.math(g.text(s), &s[i..g.end]);
                    g.end
                }
                None => after,
            },
            n if CITE.contains(&n) || REF.contains(&n) => {
                let kind = if CITE.contains(&n) {
                    PlaceholderKind::Citation
                } else {
                    PlaceholderKind::Ref
                };
                let args = skip_cite_notes(s, skip_star(s, after));
                match group(s, args) {
                    Some(g) => {
                        let raw = &s[i..g.end];
                        self.placeholder(kind, raw, raw, raw);
                        g.end
                    }
                    None => after,
                }
            }
            "url" | "nolinkurl" => match group(s, after) {
                Some(g) => {
                    let url = g.text(s);
                    self.placeholder(PlaceholderKind::Url, url, url, &s[i..g.end]);
                    g.end
                }
                None => after,
            },
            "href" => match (
                group(s, after),
                group(s, group(s, after).map_or(after, |g| g.end)),
            ) {
                (Some(url), Some(text)) => {
                    self.run(text.text(s));
                    self.out.push_str(" (");
                    let u = url.text(s);
                    self.placeholder(PlaceholderKind::Url, u, u, &format!("\\url{{{u}}}"));
                    self.out.push(')');
                    text.end
                }
                _ => after,
            },
            n if CODE.contains(&n) => match group(s, after) {
                Some(g) => {
                    let code = g.text(s);
                    self.placeholder(PlaceholderKind::CodeInline, code, code, &s[i..g.end]);
                    g.end
                }
                None => after,
            },
            "verb" | "lstinline" => {
                let after = skip_optionals(s, skip_star(s, after));
                if let Some(g) = group(s, after) {
                    let code = g.text(s);
                    self.placeholder(PlaceholderKind::CodeInline, code, code, &s[i..g.end]);
                    return g.end;
                }
                let Some(d) = s[after..].chars().next() else {
                    return after;
                };
                let start = after + d.len_utf8();
                match s[start..].find(d) {
                    Some(rel) => {
                        let code = &s[start..start + rel];
                        let end = start + rel + d.len_utf8();
                        self.placeholder(PlaceholderKind::CodeInline, code, code, &s[i..end]);
                        end
                    }
                    None => after,
                }
            }
            "footnote" | "footnotetext" => {
                let args = skip_optionals(s, after);
                match group(s, args) {
                    Some(g) => {
                        self.notes.push(g.text(s).to_owned());
                        if let Some(capture) = self.capture.as_mut() {
                            capture
                                .footnotes
                                .push((s[i..args].trim_end().to_owned(), g.text(s).to_owned()));
                        }
                        g.end
                    }
                    None => after,
                }
            }
            n if DROP_ONE.contains(&n) => {
                let args = skip_optionals(s, skip_star(s, after));
                let end = group(s, args).map_or(args, |g| g.end);
                if KEPT.contains(&n) {
                    self.keep(&s[i..end]);
                }
                end
            }
            n if DROP_BARE.contains(&n) => {
                let end = skip_empty_group(s, skip_star(s, after));
                if KEPT.contains(&n) {
                    self.keep(&s[i..end]);
                }
                end
            }
            "addcontentsline" => skip_groups(s, after, 3),
            // apacite: the title twice, as written and in sentence case.
            "APACrefatitle" | "APACrefbtitle" => {
                let end = self.keep_arg(s, after);
                skip_groups(s, end, 1)
            }
            "APACjournalVolNumPages" => self.joined_args(s, after, 4),
            "setlength" | "addtolength" | "setcounter" | "fontsize" => skip_groups(s, after, 2),
            "cmidrule" => {
                let p = delimited(s, after, b'(', b')').map_or(after, |g| g.end);
                group(s, skip_optionals(s, p)).map_or(p, |g| g.end)
            }
            "textcolor" | "colorbox" => {
                let p = skip_groups(s, skip_optionals(s, after), 1);
                self.keep_arg(s, p)
            }
            "multicolumn" => self.keep_arg(s, skip_groups(s, after, 2)),
            "multirow" => {
                let p = skip_groups(s, skip_optionals(s, after), 1);
                let p = skip_optionals(s, p);
                let p = skip_groups(s, p, 1);
                self.keep_arg(s, skip_optionals(s, p))
            }
            n if self.alloc.is_some() && format_style(n).is_some() => {
                let args = skip_optionals(s, skip_star(s, after));
                match (group(s, args), format_style(n)) {
                    (Some(g), Some(style)) => {
                        self.formatted(style, g.text(s), &s[i..g.start]);
                        g.end
                    }
                    _ => args,
                }
            }
            n if KEEP_ARG.contains(&n) => self.keep_arg(s, skip_optionals(s, skip_star(s, after))),
            n => {
                if let Some((_, text)) = ABBREVIATIONS.iter().find(|(m, _)| *m == n) {
                    self.out.push_str(text);
                    return skip_empty_group(s, after);
                }
                // Unknown command: drop it; following `{…}` content is kept as text.
                self.unknown.insert(n.to_owned());
                skip_star(s, after)
            }
        }
    }

    /// `inner` between the marks of a formatting pair of `style`; `open` is the TeX
    /// before it (`\textbf{`), recorded when capturing. Without words inside (bold
    /// math, an empty group) the marks are left out.
    fn formatted(&mut self, style: &str, inner: &str, open: &str) {
        let start = self.out.len();
        let raws = self.capture.as_ref().map_or(0, |c| c.raws.len());
        self.run(inner);
        let words = placeholder::strip(&self.out[start..], "")
            .chars()
            .any(char::is_alphanumeric);
        let Some(alloc) = self.alloc.as_deref_mut().filter(|_| words) else {
            return;
        };
        let token = alloc.insert(PlaceholderKind::Format, style);
        let close = token.replacen('⟦', "⟦/", 1);
        self.out.insert_str(start, &token);
        self.out.push_str(&close);
        if let Some(capture) = self.capture.as_mut() {
            capture.raws.insert(raws, open.to_owned());
            capture.raws.push("}".to_owned());
        }
    }

    fn keep_arg(&mut self, s: &str, pos: usize) -> usize {
        match group(s, pos) {
            Some(g) => {
                self.run(g.text(s));
                g.end
            }
            None => pos,
        }
    }

    /// Up to `n` arguments as text, the non-empty ones separated by commas.
    fn joined_args(&mut self, s: &str, mut pos: usize, n: usize) -> usize {
        let mut first = true;
        for _ in 0..n {
            let Some(g) = group(s, pos) else { break };
            pos = g.end;
            if !g.text(s).trim().is_empty() {
                if !first {
                    self.out.push_str(", ");
                }
                first = false;
                self.run(g.text(s));
            }
        }
        pos
    }

    fn delimited_math(&mut self, s: &str, i: usize, start: usize, close: &str) -> usize {
        match s[start..].find(close) {
            Some(rel) => {
                let end = start + rel + close.len();
                self.math(&s[start..start + rel], &s[i..end]);
                end
            }
            None => start,
        }
    }

    /// `\'e`, `\'{e}`, `\"o`, `\c{c}`… Returns `None` if `name` is not an accent here.
    fn accent(&mut self, s: &str, name: &str, after: usize) -> Option<usize> {
        let mark = match name {
            "'" => '\u{301}',
            "`" => '\u{300}',
            "^" => '\u{302}',
            "\"" => '\u{308}',
            "~" => '\u{303}',
            "=" => '\u{304}',
            "." => '\u{307}',
            "c" => '\u{327}',
            "v" => '\u{30C}',
            "u" => '\u{306}',
            "H" => '\u{30B}',
            "r" => '\u{30A}',
            "k" => '\u{328}',
            _ => return None,
        };
        let letter_named = name.chars().all(|c| c.is_ascii_alphabetic());
        let (base, end) = if let Some(g) = group(s, after) {
            (g.text(s).trim().to_owned(), g.end)
        } else if letter_named {
            return None;
        } else {
            let c = s[after..].chars().next()?;
            if !c.is_alphabetic() {
                return None;
            }
            (c.to_string(), after + c.len_utf8())
        };
        let base = match base.as_str() {
            "\\i" => "i".to_owned(),
            "\\j" => "j".to_owned(),
            _ => base,
        };
        self.out.push_str(&compose(&base, mark));
        Some(end)
    }
}

/// Skips the optional arguments of a citation: `[…]`, and apacite's `<…>` directly
/// after the command.
fn skip_cite_notes(s: &str, pos: usize) -> usize {
    let prefix = delimited(s, pos, b'<', b'>')
        .filter(|g| group(s, skip_optionals(s, g.end)).is_some())
        .map_or(pos, |g| g.end);
    skip_optionals(s, prefix)
}

/// Skips `{}` right after a command (as in `\LaTeX{}`).
fn skip_empty_group(s: &str, pos: usize) -> usize {
    if s[pos..].starts_with("{}") {
        pos + 2
    } else {
        pos
    }
}

/// Base letter + combining mark, precomposed for common Latin letters.
fn compose(base: &str, mark: char) -> String {
    const TABLE: &[(char, char, char)] = &[
        ('a', '\u{301}', 'á'),
        ('e', '\u{301}', 'é'),
        ('i', '\u{301}', 'í'),
        ('o', '\u{301}', 'ó'),
        ('u', '\u{301}', 'ú'),
        ('y', '\u{301}', 'ý'),
        ('c', '\u{301}', 'ć'),
        ('n', '\u{301}', 'ń'),
        ('s', '\u{301}', 'ś'),
        ('z', '\u{301}', 'ź'),
        ('E', '\u{301}', 'É'),
        ('A', '\u{301}', 'Á'),
        ('O', '\u{301}', 'Ó'),
        ('a', '\u{300}', 'à'),
        ('e', '\u{300}', 'è'),
        ('i', '\u{300}', 'ì'),
        ('o', '\u{300}', 'ò'),
        ('u', '\u{300}', 'ù'),
        ('a', '\u{302}', 'â'),
        ('e', '\u{302}', 'ê'),
        ('i', '\u{302}', 'î'),
        ('o', '\u{302}', 'ô'),
        ('u', '\u{302}', 'û'),
        ('a', '\u{308}', 'ä'),
        ('e', '\u{308}', 'ë'),
        ('i', '\u{308}', 'ï'),
        ('o', '\u{308}', 'ö'),
        ('u', '\u{308}', 'ü'),
        ('A', '\u{308}', 'Ä'),
        ('O', '\u{308}', 'Ö'),
        ('U', '\u{308}', 'Ü'),
        ('a', '\u{303}', 'ã'),
        ('o', '\u{303}', 'õ'),
        ('n', '\u{303}', 'ñ'),
        ('c', '\u{327}', 'ç'),
        ('C', '\u{327}', 'Ç'),
        ('s', '\u{30C}', 'š'),
        ('c', '\u{30C}', 'č'),
        ('z', '\u{30C}', 'ž'),
        ('r', '\u{30C}', 'ř'),
        ('S', '\u{30C}', 'Š'),
        ('C', '\u{30C}', 'Č'),
        ('a', '\u{30A}', 'å'),
        ('A', '\u{30A}', 'Å'),
        ('o', '\u{30B}', 'ő'),
        ('u', '\u{30B}', 'ű'),
        ('g', '\u{306}', 'ğ'),
    ];
    let mut chars = base.chars();
    if let (Some(b), None) = (chars.next(), chars.next()) {
        if let Some((_, _, c)) = TABLE.iter().find(|(x, m, _)| *x == b && *m == mark) {
            return c.to_string();
        }
    }
    format!("{base}{mark}")
}

/// Collapses whitespace, trims, and removes spaces left before closing punctuation.
pub(crate) fn tidy(s: &str) -> String {
    tidy_spaces(&spaces_outside_marks(&tidy_spaces(s)))
}

/// Moves a space just inside a formatting pair outside it: `⟦F1⟧ word ⟦/F1⟧` becomes
/// ` ⟦F1⟧word⟦/F1⟧ `, so that the styled text starts and ends with a word.
fn spaces_outside_marks(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 4);
    let mut rest = s;
    while let Some(open) = rest.find('⟦') {
        let Some(len) = rest[open..].find('⟧') else {
            break;
        };
        let end = open + len + '⟧'.len_utf8();
        let token = &rest[open..end];
        out.push_str(&rest[..open]);
        let inner = &token['⟦'.len_utf8()..token.len() - '⟧'.len_utf8()];
        if inner.starts_with('F') && rest[end..].starts_with(' ') {
            out.push(' ');
            out.push_str(token);
            rest = &rest[end + 1..];
            continue;
        }
        if inner.starts_with("/F") && out.ends_with(' ') {
            out.pop();
            out.push_str(token);
            out.push(' ');
        } else {
            out.push_str(token);
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

fn tidy_spaces(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_whitespace() {
            if !out.is_empty() && !out.ends_with(' ') {
                out.push(' ');
            }
            continue;
        }
        if matches!(c, ',' | '.' | ';' | ':' | '!' | '?' | ')') && out.ends_with(' ') {
            out.pop();
        }
        out.push(c);
    }
    // "( ⟦U1⟧)" → "(⟦U1⟧)"
    let out = out.replace("( ", "(");
    out.trim().to_owned()
}

/// The style of a formatting command kept as a pair of marks, if it is one.
fn format_style(name: &str) -> Option<&'static str> {
    match name {
        "textbf" => Some(style::BOLD),
        "textit" | "emph" | "textsl" => Some(style::ITALIC),
        "underline" | "uline" => Some(style::UNDERLINE),
        _ => None,
    }
}
/// The end of the length after `\hskip` and the like, which has no braces:
/// `0.9em plus 0.3em minus 0.3em`, `-2pt`, `.5\linewidth`. `from` if there is none.
fn skip_glue(s: &str, from: usize) -> usize {
    let Some(mut end) = skip_length(s, from) else {
        return from;
    };
    for word in ["plus", "minus"] {
        let at = skip_blanks(s, end);
        if s[at..].starts_with(word)
            && let Some(next) = skip_length(s, at + word.len())
        {
            end = next;
        }
    }
    end
}

/// The end of one length (a number and a unit, or a length command) at `from`.
fn skip_length(s: &str, from: usize) -> Option<usize> {
    let start = skip_blanks(s, from);
    let signed = start + s[start..].len() - s[start..].trim_start_matches(['-', '+']).len();
    let number = signed
        + s[signed..]
            .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ','))
            .unwrap_or(s.len() - signed);
    let unit = skip_blanks(s, number);
    if s[unit..].starts_with('\\') {
        let (name, end) = command_name(s, unit + 1);
        return (!name.is_empty()).then_some(end);
    }
    if number == signed {
        return None;
    }
    [
        "filll", "fill", "fil", "em", "ex", "pt", "pc", "in", "bp", "cm", "mm", "dd", "cc", "sp",
        "mu",
    ]
    .into_iter()
    .find(|u| s[unit..].starts_with(u))
    .map(|u| unit + u.len())
}

fn skip_blanks(s: &str, from: usize) -> usize {
    s.len() - s[from..].trim_start_matches([' ', '\t']).len()
}
