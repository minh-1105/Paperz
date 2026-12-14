//! Splitting author lists written as plain text: `A. Doe, B. Roe and C. Poe`.

/// Words that mark a piece of an author line as an affiliation.
const AFFILIATION_WORDS: &[&str] = &[
    "university",
    "universität",
    "université",
    "universidad",
    "institute",
    "institut",
    "college",
    "school",
    "department",
    "faculty",
    "laboratory",
    "laboratories",
    "lab",
    "labs",
    "center",
    "centre",
    "academy",
    "research",
    "corporation",
    "company",
    "inc",
    "ltd",
    "team",
    "group",
    "member",
    "fellow",
];

/// Lowercase words that occur inside names.
const PARTICLES: &[&str] = &[
    "van", "von", "der", "den", "de", "del", "della", "di", "da", "dos", "du", "la", "le", "ten",
    "ter", "bin", "ibn", "al", "el", "y", "e", "zu",
];

const SUFFIXES: &[&str] = &["jr", "sr", "ii", "iii", "iv", "phd", "md"];

/// The names in `text`, split at commas and the word "and". If any piece does not
/// look like a full name, such as an affiliation, `text` is returned as one piece:
/// a list left together is better than an author who does not exist.
pub(super) fn split_names(text: &str) -> Vec<String> {
    let names = pieces(text);
    if names.len() > 1 && names.iter().all(|n| looks_like_name(n)) {
        return names;
    }
    let whole = text.trim_matches(|c: char| c == ',' || c.is_whitespace());
    if whole.is_empty() {
        Vec::new()
    } else {
        vec![whole.to_owned()]
    }
}

/// Whether every piece of `text` looks like a name.
pub(super) fn only_names(text: &str) -> bool {
    let names = pieces(text);
    !names.is_empty() && names.iter().all(|n| looks_like_name(n))
}

/// Whether a list of names goes on after `text`.
pub(super) fn is_unfinished(text: &str) -> bool {
    let text = text.trim_end();
    text.ends_with(',') || text.ends_with(" and")
}

fn pieces(text: &str) -> Vec<String> {
    let mut pieces: Vec<String> = Vec::new();
    for part in text.split(',') {
        let mut words: Vec<&str> = Vec::new();
        let mut parts = Vec::new();
        for word in part.split_whitespace() {
            if matches!(word, "and" | "&") {
                parts.push(std::mem::take(&mut words).join(" "));
            } else {
                words.push(word);
            }
        }
        parts.push(words.join(" "));
        for piece in parts.into_iter().filter(|p| !p.is_empty()) {
            match pieces.last_mut() {
                Some(name) if is_suffix(&piece) => {
                    name.push_str(", ");
                    name.push_str(&piece);
                }
                _ => pieces.push(piece),
            }
        }
    }
    pieces
}

fn is_suffix(piece: &str) -> bool {
    SUFFIXES.contains(&piece.replace('.', "").to_lowercase().as_str())
}

fn looks_like_name(piece: &str) -> bool {
    let name = piece.split(',').next().unwrap_or_default();
    let words: Vec<&str> = name.split_whitespace().collect();
    (2..=6).contains(&words.len())
        && !name.contains(|c: char| c.is_ascii_digit() || matches!(c, '@' | '/' | ':'))
        && words.iter().all(|word| {
            let lower = word.trim_end_matches('.').to_lowercase();
            !AFFILIATION_WORDS.contains(&lower.as_str())
                && (PARTICLES.contains(word) || !word.starts_with(char::is_lowercase))
        })
}
