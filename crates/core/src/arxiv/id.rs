//! arXiv identifiers: `2401.01234`, `2401.01234v2`, `hep-th/9901001v1`, and the
//! URLs and `arXiv:` prefixes people paste.

use std::fmt;
use std::str::FromStr;

/// A validated arXiv identifier, with an optional version.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ArxivId {
    base: String,
    version: Option<u32>,
}

/// Input that is not an arXiv ID or arXiv URL.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("not an arXiv ID or arXiv URL: {0:?}")]
pub struct InvalidArxivId(pub String);

impl ArxivId {
    /// The ID without its version, e.g. `2401.01234`.
    pub fn base(&self) -> &str {
        &self.base
    }

    /// The version number, if one was given.
    pub fn version(&self) -> Option<u32> {
        self.version
    }

    /// The same ID with `version`.
    pub fn with_version(&self, version: u32) -> Self {
        Self {
            base: self.base.clone(),
            version: Some(version),
        }
    }
}

impl fmt::Display for ArxivId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.version {
            Some(v) => write!(f, "{}v{v}", self.base),
            None => f.write_str(&self.base),
        }
    }
}

impl FromStr for ArxivId {
    type Err = InvalidArxivId;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        let err = || InvalidArxivId(input.to_owned());
        let id = extract(input.trim()).ok_or_else(err)?;
        let (base, version) = split_version(id).ok_or_else(err)?;
        if is_new_style(base) || is_old_style(base) {
            Ok(Self {
                base: base.to_owned(),
                version,
            })
        } else {
            Err(err())
        }
    }
}

/// The ID part of a URL, `arXiv:` reference or bare ID.
fn extract(input: &str) -> Option<&str> {
    let lower = input.to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix("arxiv:") {
        return Some(&input[input.len() - rest.len()..]);
    }
    if !lower.contains("arxiv.org/") {
        return Some(input);
    }
    // https://arxiv.org/abs/<id>, /pdf/<id>[.pdf], /e-print/<id>, /html/<id>
    let after_host = &input[lower.find("arxiv.org/")? + "arxiv.org/".len()..];
    let (kind, rest) = after_host.split_once('/')?;
    if !matches!(kind, "abs" | "pdf" | "e-print" | "html" | "src") {
        return None;
    }
    let rest = rest.split(['?', '#']).next()?.trim_end_matches('/');
    Some(rest.strip_suffix(".pdf").unwrap_or(rest))
}

fn split_version(id: &str) -> Option<(&str, Option<u32>)> {
    match id.rfind('v') {
        Some(i) if i > 0 && id[i + 1..].bytes().all(|b| b.is_ascii_digit()) => {
            let digits = &id[i + 1..];
            if digits.is_empty() || digits.starts_with('0') {
                return None;
            }
            Some((&id[..i], Some(digits.parse().ok()?)))
        }
        _ => Some((id, None)),
    }
}

/// `YYMM.NNNN` (2007–2014) or `YYMM.NNNNN` (2015 on).
fn is_new_style(id: &str) -> bool {
    let Some((yymm, number)) = id.split_once('.') else {
        return false;
    };
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if yymm.len() != 4 || !digits(yymm) || !digits(number) {
        return false;
    }
    let month: u32 = yymm[2..].parse().unwrap_or(0);
    (1..=12).contains(&month) && (number.len() == 4 || number.len() == 5)
}

/// `archive[.SC]/YYMMNNN`, e.g. `hep-th/9901001` or `math.GT/0309136`.
fn is_old_style(id: &str) -> bool {
    let Some((archive, number)) = id.split_once('/') else {
        return false;
    };
    let (name, class) = match archive.split_once('.') {
        Some((name, class)) => (name, Some(class)),
        None => (archive, None),
    };
    !name.is_empty()
        && name.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')
        && class.is_none_or(|c| c.len() == 2 && c.bytes().all(|b| b.is_ascii_uppercase()))
        && number.len() == 7
        && number.bytes().all(|b| b.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(s: &str) -> ArxivId {
        s.parse().unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn parses_ids_urls_and_prefixes() {
        let cases = [
            ("2401.01234", "2401.01234", None),
            ("2401.01234v2", "2401.01234", Some(2)),
            ("0704.0001", "0704.0001", None),
            ("arXiv:2401.01234v3", "2401.01234", Some(3)),
            ("  ARXIV:2401.01234 ", "2401.01234", None),
            ("https://arxiv.org/abs/2401.01234", "2401.01234", None),
            ("https://arxiv.org/abs/2401.01234v2/", "2401.01234", Some(2)),
            (
                "http://arxiv.org/pdf/2401.01234v1.pdf",
                "2401.01234",
                Some(1),
            ),
            (
                "https://arxiv.org/pdf/2401.01234?context=cs",
                "2401.01234",
                None,
            ),
            (
                "https://export.arxiv.org/abs/2401.01234#x",
                "2401.01234",
                None,
            ),
            (
                "https://arxiv.org/e-print/2401.01234v4",
                "2401.01234",
                Some(4),
            ),
            ("hep-th/9901001", "hep-th/9901001", None),
            ("math.GT/0309136v1", "math.GT/0309136", Some(1)),
            (
                "https://arxiv.org/abs/hep-th/9901001v2",
                "hep-th/9901001",
                Some(2),
            ),
        ];
        for (input, base, version) in cases {
            let id = parse(input);
            assert_eq!((id.base(), id.version()), (base, version), "{input}");
        }
        assert_eq!(parse("2401.01234v2").to_string(), "2401.01234v2");
        assert_eq!(
            parse("2401.01234").with_version(5).to_string(),
            "2401.01234v5"
        );
    }

    #[test]
    fn rejects_everything_else() {
        for input in [
            "",
            "2401.123",
            "2401.123456",
            "2413.01234",
            "2401.01234v",
            "2401.01234v0",
            "2401.01234v01",
            "hep-th/990100",
            "HEP-TH/9901001",
            "math.gt/0309136",
            "https://example.org/abs/2401.01234",
            "https://arxiv.org/list/cs.CL/recent",
            "../../etc/passwd",
            "2401.01234/../x",
        ] {
            assert!(input.parse::<ArxivId>().is_err(), "{input:?}");
        }
    }
}
