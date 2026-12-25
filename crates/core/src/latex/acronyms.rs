//! Acronyms of the `glossaries` and `glossaries-extra` packages (`\newacronym`,
//! `\newabbreviation`, used with `\gls`, `\glspl`, `\acrshort`…) and of the `acronym` package
//! (`\acro`, used with `\ac`, `\acs`, `\acl`…), written out as a reader of the PDF sees them.
//!
//! Run inside the macro expander, so uses are met in source order: the first `\gls{llm}` is
//! "Large Language Model (LLM)", later ones "LLM". `\glsreset`, `\glsunset`, `\acreset` and
//! `\acused` change that as in LaTeX. Definitions and the commands that print a list
//! (`\printglossaries`, `\printacronyms`…) leave no text. A use of an unknown key keeps the key,
//! as before this module existed.
//!
//! Not the packages themselves: no glossary styles (always "long (short)" at first use), no
//! `first=`/`text=` keys, no entries other than acronyms.

use std::collections::{HashMap, HashSet};

use super::scan::{command_name, find_unescaped, group, optional, skip_star};

/// Commands that define an acronym.
const DEFINITIONS: &[&str] = &[
    "newacronym",
    "newabbreviation",
    "acro",
    "acrodef",
    "acroplural",
];

/// Commands that print nothing in the text (lists, set-up).
const SILENT: &[&str] = &[
    "makeglossaries",
    "makenoidxglossaries",
    "printglossaries",
    "printnoidxglossaries",
    "printglossary",
    "printnoidxglossary",
    "printacronyms",
    "printabbreviations",
    "glsaddall",
    "glsadd",
    "setacronymstyle",
    "setabbreviationstyle",
    "acresetall",
    "glsresetall",
    "glsunsetall",
    "glsreset",
    "glsunset",
    "acreset",
    "acused",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Form {
    /// Long and short at the first use, short after.
    Auto,
    Short,
    Long,
    /// Always long and short.
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Case {
    Keep,
    /// First letter in capitals (`\Gls`).
    First,
    /// All in capitals (`\GLS`).
    All,
}

/// How a use command prints its entry.
#[derive(Debug, Clone, Copy)]
struct Use {
    form: Form,
    plural: bool,
    case: Case,
    /// `acronym` package syntax: `*` means "do not mark as used".
    acronym_package: bool,
}

fn use_of(name: &str) -> Option<Use> {
    let glossaries = |form, plural, case| Use {
        form,
        plural,
        case,
        acronym_package: false,
    };
    let acronym = |form, plural, case| Use {
        form,
        plural,
        case,
        acronym_package: true,
    };
    use Case::{All, First, Keep};
    use Form::{Auto, Full, Long, Short};
    Some(match name {
        "gls" => glossaries(Auto, false, Keep),
        "Gls" => glossaries(Auto, false, First),
        "GLS" => glossaries(Auto, false, All),
        "glspl" => glossaries(Auto, true, Keep),
        "Glspl" => glossaries(Auto, true, First),
        "GLSpl" => glossaries(Auto, true, All),
        "acrshort" | "glsentryshort" | "glsxtrshort" | "glstext" => glossaries(Short, false, Keep),
        "Acrshort" | "Glsentryshort" | "Glsxtrshort" | "Glstext" => glossaries(Short, false, First),
        "ACRshort" | "GLSxtrshort" => glossaries(Short, false, All),
        "acrshortpl" | "glsentryshortpl" | "glsxtrshortpl" | "glsplural" => {
            glossaries(Short, true, Keep)
        }
        "Acrshortpl" | "Glsxtrshortpl" | "Glsplural" => glossaries(Short, true, First),
        "acrlong" | "glsentrylong" | "glsxtrlong" => glossaries(Long, false, Keep),
        "Acrlong" | "Glsentrylong" | "Glsxtrlong" => glossaries(Long, false, First),
        "ACRlong" => glossaries(Long, false, All),
        "acrlongpl" | "glsentrylongpl" | "glsxtrlongpl" => glossaries(Long, true, Keep),
        "Acrlongpl" | "Glsxtrlongpl" => glossaries(Long, true, First),
        "acrfull" | "glsxtrfull" => glossaries(Full, false, Keep),
        "Acrfull" | "Glsxtrfull" => glossaries(Full, false, First),
        "ACRfull" => glossaries(Full, false, All),
        "acrfullpl" | "glsxtrfullpl" => glossaries(Full, true, Keep),
        "Acrfullpl" | "Glsxtrfullpl" => glossaries(Full, true, First),
        "ac" => acronym(Auto, false, Keep),
        "Ac" => acronym(Auto, false, First),
        "acp" => acronym(Auto, true, Keep),
        "Acp" => acronym(Auto, true, First),
        "acs" | "acsu" => acronym(Short, false, Keep),
        "acsp" => acronym(Short, true, Keep),
        "acl" | "aclu" => acronym(Long, false, Keep),
        "Acl" => acronym(Long, false, First),
        "aclp" => acronym(Long, true, Keep),
        "Aclp" => acronym(Long, true, First),
        "acf" => acronym(Full, false, Keep),
        "Acf" => acronym(Full, false, First),
        "acfp" => acronym(Full, true, Keep),
        "Acfp" => acronym(Full, true, First),
        _ => return None,
    })
}

/// Whether the expander should hand command `name` to [`Acronyms::command`].
pub(crate) fn handles(name: &str) -> bool {
    DEFINITIONS.contains(&name) || SILENT.contains(&name) || use_of(name).is_some()
}

#[derive(Debug, Clone)]
struct Entry {
    short: String,
    long: String,
    short_plural: String,
    long_plural: String,
}

/// The acronyms defined so far and which have been used.
#[derive(Debug, Clone, Default)]
pub(crate) struct Acronyms {
    entries: HashMap<String, Entry>,
    used: HashSet<String>,
}

impl Acronyms {
    /// Forgets which acronyms were used, keeping the definitions (to expand a source again
    /// from its start).
    pub(crate) fn reset_uses(&mut self) {
        self.used.clear();
    }

    /// Handles command `name` (one that [`handles`]) whose arguments start at `after`: the
    /// text it prints and where its arguments end, or `None` if they are malformed.
    pub(crate) fn command(&mut self, s: &str, name: &str, after: usize) -> Option<(String, usize)> {
        if DEFINITIONS.contains(&name) {
            return self.define(s, name, after).map(|end| (String::new(), end));
        }
        if let Some(how) = use_of(name) {
            return self.print(s, after, how);
        }
        self.silent(s, name, after)
    }

    fn define(&mut self, s: &str, name: &str, after: usize) -> Option<usize> {
        match name {
            "newacronym" | "newabbreviation" => {
                let (options, p) = match optional(s, after) {
                    Some(g) => (g.text(s), g.end),
                    None => ("", after),
                };
                let key = group(s, p)?;
                let short = group(s, key.end)?;
                let long = group(s, short.end)?;
                let mut entry = Entry::new(short.text(s), long.text(s));
                for (k, v) in key_values(options) {
                    match k {
                        "shortplural" | "plural" | "short-plural" => entry.short_plural = v,
                        "longplural" | "long-plural" => entry.long_plural = v,
                        _ => {}
                    }
                }
                self.entries.insert(key.text(s).trim().to_owned(), entry);
                Some(long.end)
            }
            "acroplural" => {
                let key = group(s, skip_star(s, after))?;
                let (short, p) = match optional(s, key.end) {
                    Some(g) => (Some(g.text(s).to_owned()), g.end),
                    None => (None, key.end),
                };
                let long = group(s, p)?;
                if let Some(entry) = self.entries.get_mut(key.text(s).trim()) {
                    if let Some(short) = short {
                        entry.short_plural = short;
                    }
                    entry.long_plural = long.text(s).to_owned();
                }
                Some(long.end)
            }
            // `\acro{KEY}[short]{long}`, `\acrodef` alike.
            _ => {
                let key = group(s, skip_star(s, after))?;
                let (short, p) = match optional(s, key.end) {
                    Some(g) => (g.text(s).to_owned(), g.end),
                    None => (key.text(s).trim().to_owned(), key.end),
                };
                let long = group(s, p)?;
                self.entries.insert(
                    key.text(s).trim().to_owned(),
                    Entry::new(&short, long.text(s)),
                );
                Some(long.end)
            }
        }
    }

    fn print(&mut self, s: &str, after: usize, how: Use) -> Option<(String, usize)> {
        let starred = s[after..].starts_with('*');
        let mut p = skip_star(s, after);
        if s[p..].starts_with('+') {
            p += 1;
        }
        if !how.acronym_package
            && let Some(g) = optional(s, p)
        {
            p = g.end;
        }
        let key_group = group(s, p)?;
        let key = key_group.text(s).trim();
        let mut end = key_group.end;
        // `\gls{key}[insert]`: text added after the entry.
        let mut insert = "";
        if !how.acronym_package
            && let Some(g) = optional(s, end)
            && !s[key_group.end..g.start].contains('\n')
        {
            insert = g.text(s);
            end = g.end;
        }
        let Some(entry) = self.entries.get(key) else {
            return Some((format!("{key}{insert}"), end));
        };
        let (short, long) = if how.plural {
            (&entry.short_plural, &entry.long_plural)
        } else {
            (&entry.short, &entry.long)
        };
        let full = format!("{long} ({short})");
        let text = match how.form {
            Form::Short => short.clone(),
            Form::Long => long.clone(),
            Form::Full => full,
            Form::Auto if self.used.contains(key) => short.clone(),
            Form::Auto => full,
        };
        let marks = how.form == Form::Auto && !(how.acronym_package && starred);
        if marks {
            self.used.insert(key.to_owned());
        }
        Some((format!("{}{insert}", cased(&text, how.case)), end))
    }

    fn silent(&mut self, s: &str, name: &str, after: usize) -> Option<(String, usize)> {
        let p = skip_star(s, after);
        let p = optional(s, p).map_or(p, |g| g.end);
        let end = match name {
            "glsresetall" | "acresetall" => {
                self.used.clear();
                p
            }
            "glsunsetall" => {
                self.used.extend(self.entries.keys().cloned());
                p
            }
            "glsreset" | "acreset" => {
                let g = group(s, p)?;
                for key in g.text(s).split(',') {
                    self.used.remove(key.trim());
                }
                g.end
            }
            "glsunset" | "acused" => {
                let g = group(s, p)?;
                for key in g.text(s).split(',') {
                    self.used.insert(key.trim().to_owned());
                }
                g.end
            }
            "glsadd" | "setacronymstyle" | "setabbreviationstyle" => {
                group(s, p).map_or(p, |g| g.end)
            }
            _ => p,
        };
        Some((String::new(), end))
    }
}

impl Entry {
    fn new(short: &str, long: &str) -> Self {
        Self {
            short: short.to_owned(),
            long: long.to_owned(),
            short_plural: format!("{short}s"),
            long_plural: format!("{long}s"),
        }
    }
}

/// `key=value` pairs of an options list, split at top-level commas, values without their
/// outer braces.
fn key_values(options: &str) -> Vec<(&str, String)> {
    let mut items = Vec::new();
    let (mut depth, mut start) = (0usize, 0);
    for (i, c) in options.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                items.push(&options[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    items.push(&options[start..]);
    items
        .into_iter()
        .filter_map(|item| {
            let (k, v) = item.split_once('=')?;
            let v = v.trim();
            let v = v
                .strip_prefix('{')
                .and_then(|v| v.strip_suffix('}'))
                .unwrap_or(v);
            Some((k.trim(), v.to_owned()))
        })
        .collect()
}

fn cased(text: &str, case: Case) -> String {
    match case {
        Case::Keep => text.to_owned(),
        Case::All => text.to_uppercase(),
        Case::First => {
            let mut chars = text.chars();
            match chars.next() {
                Some(c) => c.to_uppercase().chain(chars).collect(),
                None => String::new(),
            }
        }
    }
}

/// The acronym definitions written in `text`, one after the other, to read before a source
/// that uses them (definitions in a paper's own `.sty` files, see
/// [`super::files::package_acronyms`]).
pub(crate) fn definitions(text: &str) -> String {
    let mut out = String::new();
    let mut i = 0;
    while let Some(at) = find_unescaped(text, i, "\\") {
        let (name, after) = command_name(text, at + 1);
        i = after.max(at + 1);
        if !DEFINITIONS.contains(&name) {
            continue;
        }
        let mut scratch = Acronyms::default();
        if let Some(end) = scratch.define(text, name, after) {
            out.push_str(&text[at..end]);
            out.push('\n');
            i = end;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::macros::expand;

    fn run(s: &str) -> String {
        expand(s).text
    }

    const DEFS: &str = r"\newacronym[plural=LLMs, longplural={Large Language Models}]{llm}{LLM}{Large Language Model}\newacronym{tsad}{TSAD}{Time-Series Anomaly Detection}";

    #[test]
    fn first_use_is_long_and_short_then_short() {
        let src = format!(r"{DEFS}We use \gls{{llm}}. Then \gls{{llm}} again.");
        assert_eq!(
            run(&src),
            "We use Large Language Model (LLM). Then LLM again."
        );
    }

    #[test]
    fn plurals_and_capitals() {
        let src = format!(r"{DEFS}\Glspl{{llm}} help; \glspl{{llm}} too. \GLS{{tsad}}");
        assert_eq!(
            run(&src),
            "Large Language Models (LLMs) help; LLMs too. TIME-SERIES ANOMALY DETECTION (TSAD)"
        );
    }

    #[test]
    fn default_plurals_add_an_s() {
        let src = format!(r"{DEFS}\acrshortpl{{tsad}} and \acrlongpl{{tsad}}");
        assert_eq!(run(&src), "TSADs and Time-Series Anomaly Detections");
    }

    #[test]
    fn short_long_and_full_forms_do_not_count_as_first_use() {
        let src = format!(r"{DEFS}\acrshort{{llm}}, \acrlong{{llm}}, \acrfull{{llm}}; \gls{{llm}}");
        assert_eq!(
            run(&src),
            "LLM, Large Language Model, Large Language Model (LLM); Large Language Model (LLM)"
        );
    }

    #[test]
    fn reset_and_unset() {
        let src =
            format!(r"{DEFS}\gls{{llm}} \glsreset{{llm}}\gls{{llm}} \glsunset{{tsad}}\gls{{tsad}}");
        assert_eq!(
            run(&src),
            "Large Language Model (LLM) Large Language Model (LLM) TSAD"
        );
    }

    #[test]
    fn options_and_inserts() {
        let src = format!(r"{DEFS}\gls[hyper=false]{{tsad}}\gls*{{tsad}}['s] method");
        assert_eq!(
            run(&src),
            "Time-Series Anomaly Detection (TSAD)TSAD's method"
        );
    }

    #[test]
    fn acronym_package() {
        let src = r"\begin{acronym}[TDMA]\acro{CDMA}{Code Division Multiple Access}\acro{gsm}[GSM]{Global System for Mobile communication}\end{acronym}Use \ac{CDMA}, \ac{CDMA}, \acs{gsm}, \acl{gsm}, \ac*{gsm}, \ac{gsm}.";
        assert_eq!(
            run(src),
            "Use Code Division Multiple Access (CDMA), CDMA, GSM, Global System for Mobile communication, Global System for Mobile communication (GSM), Global System for Mobile communication (GSM)."
        );
    }

    #[test]
    fn unknown_keys_and_lists() {
        let src = r"\makeglossaries See \gls{nope}.\printglossary[type=\acronymtype]\printacronyms";
        assert_eq!(run(src), " See nope.");
    }

    #[test]
    fn definitions_are_collected_from_any_text() {
        let sty =
            r"\RequirePackage{glossaries}\newcommand\x{y}\newacronym{a}{A}{Alpha}\acro{B}{Beta}";
        assert_eq!(
            super::definitions(sty),
            "\\newacronym{a}{A}{Alpha}\n\\acro{B}{Beta}\n"
        );
    }
}
