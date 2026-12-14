//! Low-level LaTeX scanning helpers. Positions are byte offsets into `s`;
//! every delimiter searched for is ASCII, so offsets always fall on char boundaries.

/// A `{…}` or `[…]` group: inner text is `s[inner.0..inner.1]`, scanning resumes at `end`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Group {
    pub start: usize,
    pub stop: usize,
    pub end: usize,
}

impl Group {
    pub fn text<'a>(&self, s: &'a str) -> &'a str {
        &s[self.start..self.stop]
    }
}

/// Reads a command name starting right after a backslash at `start`.
/// Letters form a name (`section`); otherwise the name is one character (`%`, `\\`, `[`).
pub(crate) fn command_name(s: &str, start: usize) -> (&str, usize) {
    let bytes = s.as_bytes();
    let mut end = start;
    while end < bytes.len() && bytes[end].is_ascii_alphabetic() {
        end += 1;
    }
    if end > start {
        return (&s[start..end], end);
    }
    match s[start..].chars().next() {
        Some(c) => (&s[start..start + c.len_utf8()], start + c.len_utf8()),
        None => ("", start),
    }
}

/// Skips spaces, tabs and at most one newline (LaTeX arguments may follow on the next line,
/// but a blank line ends them).
pub(crate) fn skip_arg_space(s: &str, mut pos: usize) -> usize {
    let bytes = s.as_bytes();
    let mut newlines = 0;
    while pos < bytes.len() {
        match bytes[pos] {
            b' ' | b'\t' | b'\r' => pos += 1,
            b'\n' if newlines == 0 => {
                newlines += 1;
                pos += 1;
            }
            _ => break,
        }
    }
    pos
}

/// Skips a `*` right at `pos`.
pub(crate) fn skip_star(s: &str, pos: usize) -> usize {
    if s[pos..].starts_with('*') {
        pos + 1
    } else {
        pos
    }
}

/// Reads a `{…}` group at `pos` (after optional space), honoring nesting and escapes.
pub(crate) fn group(s: &str, pos: usize) -> Option<Group> {
    let p = skip_arg_space(s, pos);
    if !s[p..].starts_with('{') {
        return None;
    }
    let bytes = s.as_bytes();
    let mut depth = 0usize;
    let mut i = p;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 1,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(Group {
                        start: p + 1,
                        stop: i,
                        end: i + 1,
                    });
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// Reads a group delimited by `open`/`close` (e.g. `[…]`, `(…)`) at `pos`,
/// ignoring delimiters nested inside braces.
pub(crate) fn delimited(s: &str, pos: usize, open: u8, close: u8) -> Option<Group> {
    let bytes = s.as_bytes();
    let mut p = pos;
    while p < bytes.len() && matches!(bytes[p], b' ' | b'\t') {
        p += 1;
    }
    if bytes.get(p) != Some(&open) {
        return None;
    }
    let mut braces = 0usize;
    let mut i = p + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 1,
            b'{' => braces += 1,
            b'}' => braces = braces.saturating_sub(1),
            b if b == close && braces == 0 => {
                return Some(Group {
                    start: p + 1,
                    stop: i,
                    end: i + 1,
                });
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// Reads an optional `[…]` argument at `pos`.
pub(crate) fn optional(s: &str, pos: usize) -> Option<Group> {
    delimited(s, pos, b'[', b']')
}

/// Skips any number of optional `[…]` arguments.
pub(crate) fn skip_optionals(s: &str, mut pos: usize) -> usize {
    while let Some(g) = optional(s, pos) {
        pos = g.end;
    }
    pos
}

/// Skips `n` `{…}` groups (fewer if absent).
pub(crate) fn skip_groups(s: &str, mut pos: usize, n: usize) -> usize {
    for _ in 0..n {
        match group(s, pos) {
            Some(g) => pos = g.end,
            None => break,
        }
    }
    pos
}

/// True if the byte at `pos` is preceded by an odd number of backslashes.
pub(crate) fn is_escaped(s: &str, pos: usize) -> bool {
    s.as_bytes()[..pos]
        .iter()
        .rev()
        .take_while(|&&b| b == b'\\')
        .count()
        % 2
        == 1
}

/// Finds `pat` at or after `pos` that is not escaped by a backslash.
pub(crate) fn find_unescaped(s: &str, pos: usize, pat: &str) -> Option<usize> {
    let mut from = pos;
    while let Some(rel) = s[from..].find(pat) {
        let at = from + rel;
        if !is_escaped(s, at) {
            return Some(at);
        }
        from = at + pat.len();
    }
    None
}

/// Finds the `\end{name}` matching an environment whose body starts at `pos`.
/// Returns (start of `\end{name}`, position after it).
pub(crate) fn env_end(s: &str, pos: usize, name: &str) -> Option<(usize, usize)> {
    let begin = format!("\\begin{{{name}}}");
    let end = format!("\\end{{{name}}}");
    let mut depth = 1usize;
    let mut from = pos;
    loop {
        let next_end = s[from..].find(&end).map(|r| from + r)?;
        match s[from..].find(&begin).map(|r| from + r) {
            Some(b) if b < next_end => {
                depth += 1;
                from = b + begin.len();
            }
            _ => {
                depth -= 1;
                if depth == 0 {
                    return Some((next_end, next_end + end.len()));
                }
                from = next_end + end.len();
            }
        }
    }
}

/// Removes every `\name{…}` (with optional args) from `s`.
pub(crate) fn remove_command(s: &str, name: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut pos = 0;
    let needle = format!("\\{name}");
    while let Some(rel) = s[pos..].find(&needle) {
        let at = pos + rel;
        let (found, after) = command_name(s, at + 1);
        if found != name {
            out.push_str(&s[pos..after]);
            pos = after;
            continue;
        }
        out.push_str(&s[pos..at]);
        let after = skip_optionals(s, after);
        pos = group(s, after).map_or(after, |g| g.end);
    }
    out.push_str(&s[pos..]);
    out
}

/// Splits `s` at top-level (brace depth 0) occurrences of a separator.
/// `\\` row separators are recognized when `rows` is true (and a following `[…]` is skipped);
/// otherwise unescaped `&` cell separators.
pub(crate) fn split_top(s: &str, rows: bool) -> Vec<&str> {
    let bytes = s.as_bytes();
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = 0;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => {
                if rows && depth == 0 && bytes.get(i + 1) == Some(&b'\\') {
                    parts.push(&s[start..i]);
                    let after = optional(s, i + 2).map_or(i + 2, |g| g.end);
                    start = after;
                    i = after;
                    continue;
                }
                i += 2;
                continue;
            }
            b'{' => depth += 1,
            b'}' => depth = depth.saturating_sub(1),
            b'&' if !rows && depth == 0 => {
                parts.push(&s[start..i]);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    parts.push(&s[start.min(s.len())..]);
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn group_handles_nesting_and_escapes() {
        let s = r"\x{a{b}\}c} tail";
        let g = group(s, 2).unwrap_or_else(|| panic!("group"));
        assert_eq!(g.text(s), r"a{b}\}c");
        assert_eq!(&s[g.end..], " tail");
    }

    #[test]
    fn env_end_handles_nesting() {
        let s = r"a \begin{x} b \end{x} c \end{x} d";
        let (stop, end) = env_end(s, 0, "x").unwrap_or_else(|| panic!("env"));
        assert_eq!(&s[..stop], r"a \begin{x} b \end{x} c ");
        assert_eq!(&s[end..], " d");
    }

    #[test]
    fn split_rows_and_cells() {
        assert_eq!(
            split_top(r"a & b \\[2pt] c & {d & e}", true),
            vec!["a & b ", " c & {d & e}"]
        );
        assert_eq!(
            split_top(r"a & b \& c & {d & e}", false),
            vec!["a ", r" b \& c ", " {d & e}"]
        );
    }

    #[test]
    fn escaped_dollar_is_skipped() {
        assert_eq!(find_unescaped(r"a \$ b $", 0, "$"), Some(7));
    }
}

/// Splits `s` at occurrences of any command in `names` (e.g. `\and`, `\quad`):
/// only at brace depth 0, or at any depth when `any_depth` is set. A `\hspace{…}`
/// separator also consumes its argument.
pub(crate) fn split_at_commands<'a>(s: &'a str, names: &[&str], any_depth: bool) -> Vec<&'a str> {
    let bytes = s.as_bytes();
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = 0;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => {
                let (name, after) = command_name(s, i + 1);
                if (any_depth || depth == 0) && names.contains(&name) {
                    parts.push(&s[start..i]);
                    let mut end = after;
                    if name == "hspace" {
                        let p = skip_star(s, after);
                        end = group(s, p).map_or(p, |g| g.end);
                    }
                    start = end;
                    i = end;
                } else {
                    i = after.max(i + 1);
                }
                continue;
            }
            b'{' => depth += 1,
            b'}' => depth = depth.saturating_sub(1),
            _ => {}
        }
        i += 1;
    }
    parts.push(&s[start.min(s.len())..]);
    parts
}

/// `s` without inline `$…$` math (used for author names such as `Shen$^*$`).
pub(crate) fn strip_dollar_math(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_math = false;
    let mut chars = s.char_indices().peekable();
    while let Some((_, c)) = chars.next() {
        match c {
            '\\' => {
                let next = chars.next();
                if !in_math {
                    out.push(c);
                    if let Some((_, n)) = next {
                        out.push(n);
                    }
                }
            }
            '$' => in_math = !in_math,
            c if !in_math => out.push(c),
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod author_split_tests {
    use super::*;

    #[test]
    fn splits_only_at_top_level_commands() {
        let seps = ["quad", "qquad", "hspace"];
        let parts = split_at_commands(
            r"A \qquad B {\quad C} \hspace*{2em} D \andrew",
            &seps,
            false,
        );
        assert_eq!(parts, ["A ", " B {\\quad C} ", " D \\andrew"]);
        let nested = split_at_commands(r"\textbf{B \hspace{5mm} C}", &seps, true);
        assert_eq!(nested, ["\\textbf{B ", " C}"]);
    }

    #[test]
    fn strips_math() {
        assert_eq!(strip_dollar_math(r"Shen$^*$ and \$5"), r"Shen and \$5");
    }
}

/// Replaces runs of two or more `~` (spaces between allowed) with `\quad`, so
/// `Cho~ ~ ~ ~Bengio` splits like other name separators.
pub(crate) fn tilde_runs_to_quad(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '~' {
            let mut j = i;
            let mut tildes = 0;
            while j < chars.len() && (chars[j] == '~' || chars[j] == ' ') {
                if chars[j] == '~' {
                    tildes += 1;
                }
                j += 1;
            }
            if tildes >= 2 {
                out.push_str(" \\quad ");
                i = j;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

#[cfg(test)]
mod tilde_tests {
    use super::*;

    #[test]
    fn tilde_runs_become_separators() {
        assert_eq!(tilde_runs_to_quad("Cho~ ~ ~ ~Bengio"), "Cho \\quad Bengio");
        assert_eq!(tilde_runs_to_quad("Fig.~1"), "Fig.~1");
    }
}
