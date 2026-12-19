//! Prompt templates.
//!
//! A prompt file is Markdown with a front-matter block and two sections:
//!
//! ```text
//! ---
//! name: translate
//! version: 1
//! ---
//! # System
//! Trusted instructions. No variables allowed here.
//!
//! # User
//! Template with {{variables}}. Paper content goes only here, inside delimiters.
//! ```
//!
//! The built-in prompts are compiled into the binary from `prompts/*.md`.
//! **Changing a prompt's content requires bumping its `version`**: the version
//! is part of the translation cache key.

use std::collections::{BTreeMap, BTreeSet};

const SYSTEM_HEADING: &str = "# System";
const USER_HEADING: &str = "# User";

/// The prompts shipped with the app: `(name, file content)`.
const BUILTIN: &[(&str, &str)] = &[
    ("translate", include_str!("../prompts/translate.md")),
    (
        "translate_figure",
        include_str!("../prompts/translate_figure.md"),
    ),
    ("review", include_str!("../prompts/review.md")),
    ("terminology", include_str!("../prompts/terminology.md")),
];

/// Errors loading or rendering a prompt.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PromptError {
    #[error("no built-in prompt named {0:?}")]
    UnknownPrompt(String),
    #[error("prompt front matter is missing or not closed with `---`")]
    MissingFrontMatter,
    #[error("invalid front-matter line {0:?}: expected `key: value`")]
    InvalidFrontMatter(String),
    #[error("front matter is missing required field `{0}`")]
    MissingField(&'static str),
    #[error("prompt has no `{0}` section")]
    MissingSection(&'static str),
    #[error("the System section must not contain variables; put paper content in the User section")]
    VariableInSystem,
    #[error("unterminated variable starting at {0:?}")]
    UnterminatedVariable(String),
    #[error("invalid variable name {0:?}: use lowercase letters and `_`")]
    InvalidVariableName(String),
    #[error("variable `{0}` is used by the template but was not provided")]
    MissingVariable(String),
    #[error("variable `{0}` was provided but the template does not use it")]
    UnusedVariable(String),
}

/// A parsed prompt template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
    name: String,
    version: String,
    system: String,
    user: String,
}

impl Prompt {
    /// Loads a built-in prompt by name.
    pub fn builtin(name: &str) -> Result<Self, PromptError> {
        let (_, source) = BUILTIN
            .iter()
            .find(|(n, _)| *n == name)
            .ok_or_else(|| PromptError::UnknownPrompt(name.to_owned()))?;
        Self::parse(source)
    }

    /// Names of every built-in prompt.
    pub fn builtin_names() -> impl Iterator<Item = &'static str> {
        BUILTIN.iter().map(|(name, _)| *name)
    }

    /// Parses a prompt file.
    pub fn parse(source: &str) -> Result<Self, PromptError> {
        let source = source.replace("\r\n", "\n");
        let rest = source
            .strip_prefix("---\n")
            .ok_or(PromptError::MissingFrontMatter)?;
        let end = rest
            .find("\n---\n")
            .ok_or(PromptError::MissingFrontMatter)?;
        let fields = parse_front_matter(&rest[..end])?;
        let body = &rest[end + "\n---\n".len()..];

        let field = |key: &'static str| {
            fields
                .get(key)
                .filter(|v| !v.is_empty())
                .cloned()
                .ok_or(PromptError::MissingField(key))
        };
        let name = field("name")?;
        let version = field("version")?;

        let lines: Vec<&str> = body.lines().collect();
        let position = |heading: &'static str| {
            lines
                .iter()
                .position(|line| line.trim_end() == heading)
                .ok_or(PromptError::MissingSection(heading))
        };
        let system_at = position(SYSTEM_HEADING)?;
        let user_at = position(USER_HEADING)?;
        if user_at < system_at {
            return Err(PromptError::MissingSection(USER_HEADING));
        }
        let system = lines[system_at + 1..user_at].join("\n").trim().to_owned();
        let user = lines[user_at + 1..].join("\n").trim().to_owned();
        if system.is_empty() {
            return Err(PromptError::MissingSection(SYSTEM_HEADING));
        }
        if user.is_empty() {
            return Err(PromptError::MissingSection(USER_HEADING));
        }
        if !variables_in(&system)?.is_empty() {
            return Err(PromptError::VariableInSystem);
        }
        variables_in(&user)?;

        Ok(Self {
            name,
            version,
            system,
            user,
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// The prompt version, part of the translation cache key.
    pub fn version(&self) -> &str {
        &self.version
    }

    /// The trusted system instructions.
    pub fn system(&self) -> &str {
        &self.system
    }

    /// The variables the User template expects.
    pub fn variables(&self) -> BTreeSet<String> {
        // Validated in `parse`, so this cannot fail.
        variables_in(&self.user).unwrap_or_default()
    }

    /// Renders the User template. Every variable it uses must be given, and every
    /// given variable must be used.
    ///
    /// Substitution is a single pass: `{{…}}` inside a value is not expanded,
    /// so paper content cannot inject template variables.
    pub fn render_user(&self, vars: &[(&str, &str)]) -> Result<String, PromptError> {
        let values: BTreeMap<&str, &str> = vars.iter().copied().collect();
        let mut used = BTreeSet::new();
        let mut out = String::with_capacity(self.user.len());
        let mut rest = self.user.as_str();
        while let Some(start) = rest.find("{{") {
            out.push_str(&rest[..start]);
            let after = &rest[start + 2..];
            let end = after
                .find("}}")
                .ok_or_else(|| PromptError::UnterminatedVariable(rest[start..].to_owned()))?;
            let name = after[..end].trim();
            let value = values
                .get(name)
                .ok_or_else(|| PromptError::MissingVariable(name.to_owned()))?;
            out.push_str(value);
            used.insert(name);
            rest = &after[end + 2..];
        }
        out.push_str(rest);
        if let Some(unused) = values.keys().find(|name| !used.contains(*name)) {
            return Err(PromptError::UnusedVariable((*unused).to_owned()));
        }
        Ok(out)
    }
}

fn parse_front_matter(block: &str) -> Result<BTreeMap<String, String>, PromptError> {
    let mut fields = BTreeMap::new();
    for line in block.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, value) = line
            .split_once(':')
            .ok_or_else(|| PromptError::InvalidFrontMatter(line.to_owned()))?;
        let value = value.trim().trim_matches('"').to_owned();
        fields.insert(key.trim().to_owned(), value);
    }
    Ok(fields)
}

fn variables_in(template: &str) -> Result<BTreeSet<String>, PromptError> {
    let mut names = BTreeSet::new();
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        let after = &rest[start + 2..];
        let end = after
            .find("}}")
            .ok_or_else(|| PromptError::UnterminatedVariable(rest[start..].to_owned()))?;
        let name = after[..end].trim();
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_lowercase() || c == '_') {
            return Err(PromptError::InvalidVariableName(name.to_owned()));
        }
        names.insert(name.to_owned());
        rest = &after[end + 2..];
    }
    Ok(names)
}
