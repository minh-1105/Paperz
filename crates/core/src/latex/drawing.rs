//! The words drawn by a picture made in LaTeX (TikZ, pgfplots, `picture`, forest…).
//!
//! A drawing's source is code, but some of its arguments are text that ends up in the
//! figure: node texts, `label=`/`pin=` options, axis titles and labels, legend entries,
//! tick labels, `\put` texts and forest node contents. [`label_spans`] finds them as byte
//! ranges of the source, in source order, so the importer can make labels of them and the
//! in-place writer can put their translations back at the same spots. [`is_words`] tells
//! which converted labels are words worth translating; math, numbers, units, symbols and
//! code-like names stay as they are.

use std::collections::BTreeSet;

use super::scan::{command_name, group, is_escaped, optional, skip_arg_space};

/// pgfplots and TikZ options whose value is one piece of text.
const TEXT_KEYS: &[&str] = &["label", "pin", "title", "xlabel", "ylabel", "zlabel"];
/// Options whose value is a comma-separated list of texts.
const LIST_KEYS: &[&str] = &[
    "legend entries",
    "symbolic x coords",
    "symbolic y coords",
    "xticklabels",
    "yticklabels",
    "zticklabels",
];
/// Where a `label=`/`pin=` sits, written before a colon (`label=above left:Text`).
const POSITIONS: &[&str] = &[
    "above", "below", "left", "right", "north", "south", "east", "west", "center",
];
/// Boxes of the `picture` environment whose last `{…}` holds the text.
const PICTURE_BOXES: &[&str] = &["makebox", "framebox", "dashbox"];
/// Short lowercase words that are units or function names, not text.
const NOT_WORDS: &[&str] = &[
    "ms", "ns", "us", "µs", "sec", "min", "hr", "hz", "khz", "mhz", "ghz", "kg", "mg", "km", "cm",
    "mm", "nm", "db", "dpi", "px", "pt", "kb", "mb", "gb", "tb", "fps", "rpm", "log", "ln", "exp",
    "sin", "cos", "tan", "max", "arg", "lr", "conv", "fc",
];

/// Byte ranges of the label texts in `s`, the body of a drawing environment `env`
/// (without `\begin{env}`/`\end{env}`), in source order. Overlapping finds keep the
/// outer one; empty ones are dropped.
pub(crate) fn label_spans(env: &str, s: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    if env.trim_end_matches('*') == "forest" {
        forest_nodes(s, &mut spans);
    }
    nodes(s, &mut spans);
    for key in TEXT_KEYS {
        for (start, end) in key_values(s, key) {
            let (start, end) = if matches!(*key, "label" | "pin") {
                label_text(s, start, end)
            } else {
                (start, end)
            };
            spans.push(unbrace(s, start, end));
        }
    }
    for key in LIST_KEYS {
        for (start, end) in key_values(s, key) {
            list_items(s, start, end, &mut spans);
        }
    }
    for (start, end) in command_args(s, "addlegendentry") {
        spans.push((start, end));
    }
    for (start, end) in command_args(s, "legend") {
        list_items(s, start, end, &mut spans);
    }
    puts(s, &mut spans);

    let mut spans: Vec<(usize, usize)> = spans
        .into_iter()
        .map(|(start, end)| trim(s, start, end))
        .filter(|(start, end)| start < end)
        .collect();
    // Outer spans first, so a span inside one already kept is dropped.
    spans.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
    let mut kept: Vec<(usize, usize)> = Vec::new();
    for span in spans {
        match kept.last() {
            Some(last) if span.0 < last.1 => {}
            _ => kept.push(span),
        }
    }
    kept
}

/// The spans of [`label_spans`] that are also names used elsewhere in the drawing
/// (`symbolic x coords` are the coordinates of `\addplot` too), so their text cannot be
/// rewritten in place.
pub(crate) fn fixed_spans(s: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    for key in ["symbolic x coords", "symbolic y coords"] {
        for (start, end) in key_values(s, key) {
            list_items(s, start, end, &mut spans);
        }
    }
    spans
        .into_iter()
        .map(|(start, end)| trim(s, start, end))
        .collect()
}

/// True if a converted label (placeholders as `⟦…⟧`) holds at least one word: two or
/// more letters, not all capitals (an acronym), no capital after the first letter (a
/// name such as `ReLU` or `ResNet`), not a unit or function name, and not part of
/// something with a digit (`gpt-3.5-turbo`) or of code. The PDF parser's `is_words` is the
/// same rule.
pub(crate) fn is_words(text: &str) -> bool {
    let mut plain = String::with_capacity(text.len());
    let mut depth = 0usize;
    for c in text.chars() {
        match c {
            '⟦' => depth += 1,
            '⟧' => depth = depth.saturating_sub(1),
            c if depth == 0 => plain.push(c),
            _ => {}
        }
    }
    plain
        .split_whitespace()
        .filter(|chunk| !chunk.contains(char::is_numeric) && !is_code(chunk))
        .any(|chunk| {
            chunk
                .split(|c: char| !(c.is_alphanumeric() || c == '_'))
                .any(is_word)
        })
}

/// Whether `raw`, the TeX of a drawing's text, is only a call of a command the importer does
/// not know (`unknown`) that takes an optional argument after a mandatory one, such as
/// `\inputtokens{adapter color}[5][.7]`: a drawing macro of the paper (xparse style), whose
/// arguments are settings, not words.
pub(crate) fn is_macro_call(raw: &str, unknown: &BTreeSet<String>) -> bool {
    let raw = raw.trim();
    let Some(rest) = raw.strip_prefix('\\') else {
        return false;
    };
    let (name, mut p) = command_name(raw, 1);
    if !unknown.contains(name) || rest.is_empty() {
        return false;
    }
    let (mut mandatory, mut optional_after) = (false, false);
    loop {
        let q = skip_arg_space(raw, p);
        if q >= raw.len() {
            break;
        }
        if let Some(g) = group(raw, q) {
            mandatory = true;
            p = g.end;
        } else if let Some(g) = optional(raw, q) {
            optional_after |= mandatory;
            p = g.end;
        } else {
            return false;
        }
    }
    mandatory && optional_after
}

/// Whether `chunk` (without spaces) holds what only code and web addresses do: a tag,
/// `name=`, a call, `://`, a dot inside a name.
fn is_code(chunk: &str) -> bool {
    let chars: Vec<char> = chunk.chars().collect();
    let word = |i: usize| {
        chars
            .get(i)
            .is_some_and(|c| c.is_alphanumeric() || *c == '_')
    };
    let letter = |i: usize| chars.get(i).is_some_and(|c| c.is_alphabetic());
    chunk.contains('=')
        || chunk.contains("://")
        || chars.iter().enumerate().any(|(i, c)| match c {
            '<' => word(i + 1) || (chars.get(i + 1) == Some(&'/') && word(i + 2)),
            '(' => i > 0 && word(i - 1) && chars.get(i + 1) == Some(&')'),
            '.' => i > 0 && word(i - 1) && letter(i + 1) && letter(i + 2),
            _ => false,
        })
}

fn is_word(token: &str) -> bool {
    token.chars().count() >= 2
        && token.chars().all(char::is_alphabetic)
        && !token.chars().all(char::is_uppercase)
        && !token.chars().skip(1).any(char::is_uppercase)
        && !NOT_WORDS.contains(&token.to_lowercase().as_str())
}

/// Texts of TikZ nodes: `\node[…] (name) at (x,y) {text}` and the `node[…] {text}` of a
/// path, with the options, name and position in any order.
fn nodes(s: &str, spans: &mut Vec<(usize, usize)>) {
    let bytes = s.as_bytes();
    let mut from = 0;
    while let Some(rel) = s[from..].find("node") {
        let at = from + rel;
        from = at + 4;
        let before = at.checked_sub(1).map(|i| bytes[i]);
        let starts_word = match before {
            Some(b'\\') => !is_escaped(s, at - 1),
            Some(b) => !b.is_ascii_alphanumeric() && b != b'/',
            None => true,
        };
        let ends_word = bytes.get(at + 4).is_none_or(|b| !b.is_ascii_alphabetic());
        if !starts_word || !ends_word {
            continue;
        }
        let mut p = at + 4;
        loop {
            p = skip_space(s, p);
            match bytes.get(p) {
                Some(b'[') => match optional(s, p) {
                    Some(g) => p = g.end,
                    None => break,
                },
                Some(b'(') => match parens(s, p) {
                    Some(end) => p = end,
                    None => break,
                },
                Some(b'a')
                    if s[p..].starts_with("at")
                        && bytes
                            .get(p + 2)
                            .is_some_and(|b| b.is_ascii_whitespace() || *b == b'(') =>
                {
                    p += 2;
                }
                Some(b'{') => {
                    if let Some(g) = group(s, p) {
                        spans.push((g.start, g.stop));
                        from = g.end;
                    }
                    break;
                }
                _ => break,
            }
        }
    }
}

/// Values of `key=…` options: the inside of `{…}`, or the text up to the next `,`, `]`
/// or `}` at the same depth.
fn key_values(s: &str, key: &str) -> Vec<(usize, usize)> {
    let bytes = s.as_bytes();
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(rel) = s[from..].find(key) {
        let at = from + rel;
        from = at + key.len();
        let before = at.checked_sub(1).map(|i| bytes[i]);
        if before.is_some_and(|b| b.is_ascii_alphanumeric() || b == b'\\' || b == b'/') {
            continue;
        }
        let p = skip_space(s, at + key.len());
        if bytes.get(p) != Some(&b'=') {
            continue;
        }
        let p = skip_space(s, p + 1);
        if bytes.get(p) == Some(&b'{') {
            if let Some(g) = group(s, p) {
                found.push((g.start, g.stop));
                from = g.end;
            }
            continue;
        }
        let end = value_end(s, p);
        found.push((p, end));
        from = end;
    }
    found
}

/// The end of an unbraced option value starting at `p`.
fn value_end(s: &str, p: usize) -> usize {
    let bytes = s.as_bytes();
    let mut depth = 0usize;
    let mut i = p;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 1,
            b'{' => depth += 1,
            b'}' if depth == 0 => break,
            b'}' => depth -= 1,
            b',' | b']' if depth == 0 => break,
            b'\n'
                if depth == 0
                    && s[i + 1..]
                        .trim_start_matches([' ', '\t', '\r'])
                        .starts_with('\n') =>
            {
                break;
            }
            _ => {}
        }
        i += 1;
    }
    i.min(bytes.len())
}

/// The text of a `label=`/`pin=` value: without its `[options]` and its `position:`.
fn label_text(s: &str, start: usize, end: usize) -> (usize, usize) {
    let mut p = skip_space(s, start);
    if s.as_bytes().get(p) == Some(&b'[') {
        if let Some(g) = optional(s, p) {
            if g.end <= end {
                p = g.end;
            }
        }
    }
    if let Some(colon) = top_level(s, p, end, b':') {
        let position = s[p..colon].trim();
        let is_position = position.parse::<f64>().is_ok()
            || (!position.is_empty()
                && position.split_whitespace().all(|w| POSITIONS.contains(&w)));
        if is_position {
            p = colon + 1;
        }
    }
    (p, end)
}

/// Each item of a comma-separated list in `s[start..end]`.
fn list_items(s: &str, start: usize, end: usize, spans: &mut Vec<(usize, usize)>) {
    let mut item = start;
    while item <= end {
        let stop = top_level(s, item, end, b',').unwrap_or(end);
        spans.push(unbrace(s, item, stop));
        item = stop + 1;
    }
}

/// The `{…}` argument (after optional ones) of every `\name`.
fn command_args(s: &str, name: &str) -> Vec<(usize, usize)> {
    let needle = format!("\\{name}");
    let bytes = s.as_bytes();
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(rel) = s[from..].find(&needle) {
        let at = from + rel;
        from = at + needle.len();
        if is_escaped(s, at) || bytes.get(from).is_some_and(u8::is_ascii_alphabetic) {
            continue;
        }
        let mut p = from;
        while let Some(g) = optional(s, p) {
            p = g.end;
        }
        if let Some(g) = group(s, p) {
            found.push((g.start, g.stop));
            from = g.end;
        }
    }
    found
}

/// `\put(x,y){text}` of the `picture` environment, looking inside `\makebox(…)[…]{…}`.
fn puts(s: &str, spans: &mut Vec<(usize, usize)>) {
    let bytes = s.as_bytes();
    let mut from = 0;
    while let Some(rel) = s[from..].find("\\put") {
        let at = from + rel;
        from = at + 4;
        if is_escaped(s, at) || bytes.get(from).is_some_and(u8::is_ascii_alphabetic) {
            continue;
        }
        let Some(p) = parens(s, skip_space(s, from)) else {
            continue;
        };
        let Some(g) = group(s, p) else { continue };
        from = g.end;
        let (mut start, mut stop) = (g.start, g.stop);
        // `\makebox(w,h)[pos]{text}`: the text is the box's last argument.
        loop {
            let inner = skip_space(s, start);
            let Some(name) = PICTURE_BOXES
                .iter()
                .find(|b| s[inner..stop].starts_with(&format!("\\{b}")))
            else {
                break;
            };
            let mut p = inner + name.len() + 1;
            loop {
                p = skip_space(s, p);
                match bytes.get(p) {
                    Some(b'(') => match parens(s, p) {
                        Some(end) => p = end,
                        None => break,
                    },
                    Some(b'[') => match optional(s, p) {
                        Some(g) => p = g.end,
                        None => break,
                    },
                    _ => break,
                }
            }
            match group(s, p) {
                Some(g) if g.end <= stop => (start, stop) = (g.start, g.stop),
                _ => break,
            }
        }
        spans.push((start, stop));
    }
}

/// Node contents of a forest tree: `[text, options [child] [child]]`.
fn forest_nodes(s: &str, spans: &mut Vec<(usize, usize)>) {
    let bytes = s.as_bytes();
    let mut braces = 0usize;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 1,
            b'{' => braces += 1,
            b'}' => braces = braces.saturating_sub(1),
            b'[' if braces == 0 => {
                let start = i + 1;
                let stop = forest_stop(s, start);
                spans.push(unbrace(s, start, stop));
                i = stop;
                if bytes.get(stop) == Some(&b',') {
                    // Options run up to the first child or the end of the node.
                    i = forest_options_end(s, stop + 1);
                }
                continue;
            }
            _ => {}
        }
        i += 1;
    }
}

/// The first `,`, `[` or `]` at brace depth 0 at or after `p`.
fn forest_stop(s: &str, p: usize) -> usize {
    let bytes = s.as_bytes();
    let mut braces = 0usize;
    let mut i = p;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 1,
            b'{' => braces += 1,
            b'}' => braces = braces.saturating_sub(1),
            b',' | b'[' | b']' if braces == 0 => return i,
            _ => {}
        }
        i += 1;
    }
    bytes.len()
}

fn forest_options_end(s: &str, p: usize) -> usize {
    let bytes = s.as_bytes();
    let mut braces = 0usize;
    let mut i = p;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 1,
            b'{' => braces += 1,
            b'}' => braces = braces.saturating_sub(1),
            b'[' | b']' if braces == 0 => return i,
            _ => {}
        }
        i += 1;
    }
    bytes.len()
}

/// Skips a `(…)` at `p`, counting nested parentheses (`($(a)!0.5!(b)$)`). Returns the
/// position after it.
fn parens(s: &str, p: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    if bytes.get(p) != Some(&b'(') {
        return None;
    }
    let mut depth = 0usize;
    let mut i = p;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 1,
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i + 1);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// The first `target` in `s[p..end]` outside braces and math.
fn top_level(s: &str, p: usize, end: usize, target: u8) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut braces = 0usize;
    let mut math = false;
    let mut i = p;
    while i < end {
        match bytes[i] {
            b'\\' => i += 1,
            b'{' => braces += 1,
            b'}' => braces = braces.saturating_sub(1),
            b'$' => math = !math,
            b if b == target && braces == 0 && !math => return Some(i),
            _ => {}
        }
        i += 1;
    }
    None
}

/// `s[start..end]` without surrounding space and one pair of braces around all of it.
fn unbrace(s: &str, start: usize, end: usize) -> (usize, usize) {
    let (start, end) = trim(s, start, end);
    match group(s, start) {
        Some(g) if g.end == end && g.start - 1 == start => (g.start, g.stop),
        _ => (start, end),
    }
}

fn trim(s: &str, start: usize, end: usize) -> (usize, usize) {
    let text = &s[start..end];
    let lead = text.len() - text.trim_start().len();
    let tail = text.len() - text.trim_end().len();
    if lead + tail >= text.len() {
        (start, start)
    } else {
        (start + lead, end - tail)
    }
}

fn skip_space(s: &str, mut p: usize) -> usize {
    let bytes = s.as_bytes();
    while p < bytes.len() && bytes[p].is_ascii_whitespace() {
        p += 1;
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(env: &str, s: &str) -> Vec<String> {
        label_spans(env, s)
            .into_iter()
            .map(|(a, b)| s[a..b].to_owned())
            .collect()
    }

    #[test]
    fn node_texts_with_options_names_and_positions() {
        let s = r"\node[draw] (enc) at (0,1) {Encoder};
            \node (dec) [right=of enc] {Decoder};
            \draw[->] (enc) -- node[above] {hidden state} (dec);
            \node at ($(a)!0.5!(b)$) {Mid};
            \coordinate (x) at (1,1);";
        assert_eq!(
            labels("tikzpicture", s),
            ["Encoder", "Decoder", "hidden state", "Mid"]
        );
    }

    #[test]
    fn node_like_words_are_not_nodes() {
        let s = r"\tikzset{every node/.style={font=\small}}
            [node distance=2cm] \node {Each node here};";
        assert_eq!(labels("tikzpicture", s), ["Each node here"]);
    }

    #[test]
    fn label_and_pin_options_lose_their_position() {
        let s = r"\node[label=above:Input, pin={[red]-90:Output signal}] {x};
            \node[label={below left:{A, B}}] {};
            \node[label=Plain] {y};";
        assert_eq!(
            labels("tikzpicture", s),
            ["Input", "Output signal", "x", "A, B", "Plain", "y"]
        );
    }

    #[test]
    fn axis_titles_labels_and_legends() {
        let s = r"\begin{axis}[title={Training loss}, xlabel=Epoch, ylabel={Loss (\%)},
                legend entries={Ours, {Baseline, tuned}}, xticklabel={$\pgfmathprintnumber{\tick}$}]
            \addplot {x}; \addlegendentry[red]{Our method}
            \legend{One, Two}
            \end{axis}";
        assert_eq!(
            labels("tikzpicture", s),
            [
                "Training loss",
                "Epoch",
                r"Loss (\%)",
                "Ours",
                "Baseline, tuned",
                "Our method",
                "One",
                "Two"
            ]
        );
    }

    #[test]
    fn symbolic_coords_and_tick_labels() {
        let s = r"\begin{axis}[symbolic x coords={small, large}, yticklabels={low,high}]";
        assert_eq!(labels("tikzpicture", s), ["small", "large", "low", "high"]);
    }

    #[test]
    fn picture_puts_look_inside_boxes() {
        let s = r"\put(0,0){Input} \put(10,5){\makebox(0,0)[l]{Output}} \put(1,1){\line(1,0){10}}";
        assert_eq!(labels("picture", s), ["Input", "Output", r"\line(1,0){10}"]);
    }

    #[test]
    fn forest_node_contents() {
        let s = r"for tree={grow=east} [Sentence [Noun phrase, draw [{a, b}]] [Verb]]";
        assert_eq!(
            labels("forest", s),
            ["Sentence", "Noun phrase", "a, b", "Verb"]
        );
    }

    #[test]
    fn words_are_told_from_symbols_units_and_names() {
        for text in [
            "Encoder",
            "Loss (max.)",
            "p < alpha",
            "hidden ⟦m1⟧ state",
            "Độ chính xác",
        ] {
            assert!(is_words(text), "{text}");
        }
        for text in [
            "x",
            "⟦m1⟧",
            "0.5",
            "ms",
            "Hz",
            "ReLU",
            "ResNet-50",
            "BERT",
            "conv3x3",
            "3x3 conv, 64",
            "<pad>",
            "</div>",
            "href=",
            "webarena.gitlab.com",
            "gpt-3.5-turbo",
            "f()",
            "10 ms",
            "",
        ] {
            assert!(!is_words(text), "{text}");
        }
    }
}
