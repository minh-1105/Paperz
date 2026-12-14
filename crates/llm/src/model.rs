//! Which provider and model to use, written `<provider>::<model>`.

use std::fmt;
use std::str::FromStr;

/// A supported LLM provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProviderKind {
    Anthropic,
    OpenAi,
    Gemini,
    Ollama,
}

impl ProviderKind {
    pub const ALL: [ProviderKind; 4] = [
        ProviderKind::Anthropic,
        ProviderKind::OpenAi,
        ProviderKind::Gemini,
        ProviderKind::Ollama,
    ];

    /// The name used in settings, usage records and the keychain.
    pub fn as_str(self) -> &'static str {
        match self {
            ProviderKind::Anthropic => "anthropic",
            ProviderKind::OpenAi => "openai",
            ProviderKind::Gemini => "gemini",
            ProviderKind::Ollama => "ollama",
        }
    }

    /// Whether requests need an API key. Ollama runs without one.
    pub fn needs_key(self) -> bool {
        self != ProviderKind::Ollama
    }
}

impl fmt::Display for ProviderKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Why a provider or model name was not accepted.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ModelRefError {
    #[error("unknown provider {0:?}: use anthropic, openai, gemini or ollama")]
    UnknownProvider(String),
    #[error("{0:?} is not a model: write it as <provider>::<model>, e.g. ollama::<model>")]
    Malformed(String),
}

impl FromStr for ProviderKind {
    type Err = ModelRefError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.as_str() == s)
            .ok_or_else(|| ModelRefError::UnknownProvider(s.to_owned()))
    }
}

/// A model at a provider. The provider is always explicit, never guessed from the name.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ModelRef {
    provider: ProviderKind,
    name: String,
}

impl ModelRef {
    pub fn provider(&self) -> ProviderKind {
        self.provider
    }

    /// The provider's own name for the model.
    pub fn name(&self) -> &str {
        &self.name
    }
}

impl fmt::Display for ModelRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}::{}", self.provider, self.name)
    }
}

impl FromStr for ModelRef {
    type Err = ModelRefError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let malformed = || ModelRefError::Malformed(s.to_owned());
        let (provider, name) = s.trim().split_once("::").ok_or_else(malformed)?;
        let provider = provider.parse()?;
        let bad_char = |c: char| c.is_whitespace() || c.is_control();
        if name.is_empty() || name.contains("::") || name.contains(bad_char) {
            return Err(malformed());
        }
        Ok(Self {
            provider,
            name: name.to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_refs_round_trip() {
        for text in [
            "anthropic::claude-opus-5-5",
            "ollama::gemma3:4b",
            "ollama::hf.co/a/b:Q4_K_M",
        ] {
            let model: ModelRef = text.parse().unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(model.to_string(), text);
        }
    }

    #[test]
    fn the_provider_is_never_guessed() {
        let parse = |s: &str| s.parse::<ModelRef>();
        for text in [
            "claude-opus-5-5",
            "ollama::",
            "ollama::a b",
            "ollama::a::b",
            "",
        ] {
            assert!(
                matches!(parse(text), Err(ModelRefError::Malformed(_))),
                "{text}"
            );
        }
        assert!(matches!(
            parse("groq::x"),
            Err(ModelRefError::UnknownProvider(_))
        ));
    }
}
