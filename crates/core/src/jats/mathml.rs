//! MathML (presentation) to LaTeX, for formulas that come without `<tex-math>`.
//!
//! Covers what papers use: tokens, scripts, fractions, roots, fences, accents, tables.
//! A TeX annotation (`<annotation encoding="application/x-tex">`) wins when present.

use super::dom::Element;

/// Words written as operators (`\sin`), not as products of letters.
const FUNCTIONS: &[&str] = &[
    "sin", "cos", "tan", "cot", "sec", "csc", "sinh", "cosh", "tanh", "arcsin", "arccos", "arctan",
    "log", "ln", "lg", "exp", "max", "min", "sup", "inf", "lim", "det", "dim", "ker", "deg", "gcd",
    "arg", "Pr",
];

/// LaTeX for a `<math>` element (or any MathML element).
pub(crate) fn to_latex(el: &Element) -> String {
    squash(&convert(el))
}

fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn convert(el: &Element) -> String {
    let kids: Vec<&Element> = el.elements().collect();
    let arg = |i: usize| kids.get(i).map_or_else(String::new, |k| convert(k));
    match el.name.as_str() {
        "semantics" => {
            if let Some(tex) = el.children_named("annotation").find(|a| {
                a.attr("encoding")
                    .is_some_and(|e| e.contains("tex") || e.contains("latex"))
            }) {
                return tex.text().trim().to_owned();
            }
            kids.first().map_or_else(String::new, |k| convert(k))
        }
        "annotation" | "annotation-xml" | "mphantom" | "none" | "mprescripts" => String::new(),
        "mi" => identifier(&el.text()),
        "mn" => el.text().trim().to_owned(),
        "mo" => operator(el.text().trim()),
        "mtext" | "ms" => {
            let t = el.text();
            if t.trim().is_empty() {
                " ".to_owned()
            } else {
                format!("\\text{{{}}}", escape_text(&t))
            }
        }
        "mspace" => "\\ ".to_owned(),
        "msub" => format!("{}_{}", base(&arg(0)), group(&arg(1))),
        "msup" => format!("{}^{}", base(&arg(0)), group(&arg(1))),
        "msubsup" => format!("{}_{}^{}", base(&arg(0)), group(&arg(1)), group(&arg(2))),
        "munder" => under(&arg(0), &arg(1)),
        "mover" => over(&arg(0), &arg(1)),
        "munderover" => format!("{}_{}^{}", base(&arg(0)), group(&arg(1)), group(&arg(2))),
        "mfrac" => {
            if el
                .attr("linethickness")
                .is_some_and(|t| t.trim_start_matches('0').is_empty() || t == "0px")
            {
                format!("\\binom{{{}}}{{{}}}", arg(0), arg(1))
            } else {
                format!("\\frac{{{}}}{{{}}}", arg(0), arg(1))
            }
        }
        "msqrt" => format!("\\sqrt{{{}}}", row(&kids)),
        "mroot" => format!("\\sqrt[{}]{{{}}}", arg(1), arg(0)),
        "mfenced" => {
            let open = el.attr("open").unwrap_or("(");
            let close = el.attr("close").unwrap_or(")");
            let sep = el.attr("separators").unwrap_or(",").trim();
            let sep = sep.chars().next().map_or(String::new(), |c| c.to_string());
            let inner: Vec<String> = kids.iter().map(|k| convert(k)).collect();
            format!(
                "\\left{} {} \\right{}",
                fence(open),
                inner.join(&format!("{} ", operator(&sep))),
                fence(close)
            )
        }
        "mtable" => {
            let rows: Vec<String> = el
                .elements()
                .filter(|r| r.name == "mtr" || r.name == "mlabeledtr")
                .map(|r| {
                    r.elements()
                        .filter(|c| c.name == "mtd")
                        .map(convert)
                        .collect::<Vec<_>>()
                        .join(" & ")
                })
                .collect();
            format!("\\begin{{matrix}} {} \\end{{matrix}}", rows.join(" \\\\ "))
        }
        "mmultiscripts" => {
            // base, then (sub, sup) pairs; prescripts after <mprescripts/> are dropped.
            let mut out = base(&arg(0));
            let mut i = 1;
            while i + 1 < kids.len() && kids[i].name != "mprescripts" {
                let (sub, sup) = (convert(kids[i]), convert(kids[i + 1]));
                if !sub.trim().is_empty() {
                    out = format!("{out}_{}", group(&sub));
                }
                if !sup.trim().is_empty() {
                    out = format!("{out}^{}", group(&sup));
                }
                i += 2;
            }
            out
        }
        // math, mrow, mstyle, mpadded, menclose, merror, mtd and anything unknown.
        _ => {
            if kids.is_empty() {
                identifier(&el.text())
            } else {
                row(&kids)
            }
        }
    }
}

fn row(kids: &[&Element]) -> String {
    let mut out = String::new();
    for part in kids.iter().map(|k| convert(k)).filter(|p| !p.is_empty()) {
        // `\alpha x`, not `\alphax`; a space before each command reads better.
        let letter = part.starts_with(|c: char| c.is_ascii_alphabetic());
        if !out.is_empty() && (part.starts_with('\\') || (letter && ends_with_command(&out))) {
            out.push(' ');
        }
        out.push_str(&part);
    }
    out
}

fn ends_with_command(s: &str) -> bool {
    let tail = s.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    tail.len() < s.len() && tail.ends_with('\\')
}

fn identifier(text: &str) -> String {
    let t = text.trim();
    if t.chars().count() <= 1 {
        return operator(t);
    }
    if FUNCTIONS.contains(&t) {
        return format!("\\{t}");
    }
    format!("\\mathrm{{{}}}", escape_text(t))
}

fn operator(t: &str) -> String {
    let s = match t {
        "×" => "\\times",
        "−" | "–" => "-",
        "·" | "⋅" => "\\cdot",
        "±" => "\\pm",
        "∓" => "\\mp",
        "≤" | "⩽" => "\\le",
        "≥" | "⩾" => "\\ge",
        "≠" => "\\neq",
        "≈" => "\\approx",
        "∼" | "~" => "\\sim",
        "≡" => "\\equiv",
        "∝" => "\\propto",
        "∈" => "\\in",
        "∉" => "\\notin",
        "⊂" => "\\subset",
        "⊆" => "\\subseteq",
        "∪" => "\\cup",
        "∩" => "\\cap",
        "∑" => "\\sum",
        "∏" => "\\prod",
        "∫" => "\\int",
        "∂" => "\\partial",
        "∇" => "\\nabla",
        "∞" => "\\infty",
        "→" => "\\to",
        "←" => "\\leftarrow",
        "⇒" => "\\Rightarrow",
        "↔" => "\\leftrightarrow",
        "∀" => "\\forall",
        "∃" => "\\exists",
        "∘" => "\\circ",
        "…" | "⋯" => "\\dots",
        "{" => "\\{",
        "}" => "\\}",
        "%" => "\\%",
        "#" => "\\#",
        "&" => "\\&",
        "_" => "\\_",
        "|" | "∣" => "|",
        "‖" | "∥" => "\\|",
        "⟨" | "〈" => "\\langle",
        "⟩" | "〉" => "\\rangle",
        // Invisible times, function application, separator.
        "\u{2061}" | "\u{2062}" | "\u{2063}" | "\u{2064}" => "",
        other => return other.to_owned(),
    };
    s.to_owned()
}

fn fence(f: &str) -> String {
    match f {
        "" => ".".to_owned(),
        "{" => "\\{".to_owned(),
        "}" => "\\}".to_owned(),
        "⟨" | "〈" => "\\langle".to_owned(),
        "⟩" | "〉" => "\\rangle".to_owned(),
        "‖" | "∥" => "\\|".to_owned(),
        other => other.to_owned(),
    }
}

/// A script's base: wrapped when it is more than one token.
fn base(s: &str) -> String {
    let s = s.trim();
    if s.chars().count() <= 1
        || (s.starts_with('\\') && s[1..].chars().all(|c| c.is_ascii_alphabetic()))
    {
        s.to_owned()
    } else {
        format!("{{{s}}}")
    }
}

fn group(s: &str) -> String {
    format!("{{{}}}", s.trim())
}

fn under(b: &str, u: &str) -> String {
    match b.trim() {
        "\\sum" | "\\prod" | "\\lim" | "\\max" | "\\min" | "\\sup" | "\\inf" | "\\int" => {
            format!("{}_{}", b.trim(), group(u))
        }
        _ if u.trim() == "_" || u.trim() == "\\_" => format!("\\underline{{{}}}", b.trim()),
        _ => format!("\\underset{{{}}}{{{}}}", u.trim(), b.trim()),
    }
}

fn over(b: &str, o: &str) -> String {
    let accent = match o.trim() {
        "^" | "ˆ" => "hat",
        "¯" | "‾" | "-" | "_" => "bar",
        "~" | "˜" | "\\sim" => "tilde",
        "→" | "\\to" => "vec",
        "." | "˙" => "dot",
        "¨" => "ddot",
        _ => {
            return match b.trim() {
                "\\sum" | "\\prod" | "\\int" => format!("{}^{}", b.trim(), group(o)),
                _ => format!("\\overset{{{}}}{{{}}}", o.trim(), b.trim()),
            };
        }
    };
    format!("\\{accent}{{{}}}", b.trim())
}

fn escape_text(t: &str) -> String {
    t.chars()
        .map(|c| match c {
            '\\' => "\\backslash ".to_owned(),
            '{' | '}' | '%' | '#' | '&' | '_' | '$' => format!("\\{c}"),
            c => c.to_string(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::dom::parse;
    use super::*;

    fn latex(xml: &str) -> String {
        to_latex(&parse(xml).unwrap_or_else(|e| panic!("{e}")))
    }

    #[test]
    fn common_constructs() {
        assert_eq!(
            latex(
                "<math><msup><mi>x</mi><mn>2</mn></msup><mo>+</mo><msub><mi>α</mi><mi>i</mi></msub></math>"
            ),
            "x^{2}+α_{i}"
        );
        assert_eq!(
            latex(
                "<math><mfrac><mrow><mi>a</mi><mo>−</mo><mi>b</mi></mrow><msqrt><mi>n</mi></msqrt></mfrac></math>"
            ),
            "\\frac{a-b}{\\sqrt{n}}"
        );
        assert_eq!(
            latex(
                "<math><munderover><mo>∑</mo><mrow><mi>i</mi><mo>=</mo><mn>1</mn></mrow><mi>N</mi></munderover><mi>log</mi><mi>p</mi></math>"
            ),
            "\\sum_{i=1}^{N} \\log p"
        );
        assert_eq!(
            latex("<math><mover><mi>x</mi><mo>^</mo></mover><mo>≤</mo><mtext>mean</mtext></math>"),
            "\\hat{x} \\le \\text{mean}"
        );
        assert_eq!(
            latex("<math><mfenced open=\"[\" close=\"]\"><mi>a</mi><mi>b</mi></mfenced></math>"),
            "\\left[ a, b \\right]"
        );
    }

    #[test]
    fn a_tex_annotation_wins() {
        assert_eq!(
            latex(
                "<math><semantics><mi>x</mi><annotation encoding=\"application/x-tex\">\\hat{x}</annotation></semantics></math>"
            ),
            "\\hat{x}"
        );
    }
}
