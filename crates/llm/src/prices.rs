//! Estimated cost of a request, from the providers' published prices.
//!
//! Checked on 2026-12-14: standard tier, text, no caching discount, shortest prompt tier
//! (a translation prompt is far below every tier limit).
//! - <https://platform.claude.com/docs/en/about-claude/pricing>
//! - <https://developers.openai.com/api/docs/pricing>
//! - <https://aistudio.google.com/docs/pricing>

use crate::model::ProviderKind;
use crate::provider::Usage;

/// Model, then USD per million input and output tokens.
type Price = (&'static str, f64, f64);

const ANTHROPIC: &[Price] = &[
    ("claude-fable-5-2", 8.0, 40.0),
    ("claude-fable-5-1", 10.0, 50.0),
    ("claude-fable-5", 10.0, 50.0),
    ("claude-opus-5-5", 4.0, 20.0),
    ("claude-opus-5", 5.0, 25.0),
    ("claude-opus-4-8", 5.0, 25.0),
    ("claude-opus-4-7", 5.0, 25.0),
    ("claude-opus-4-6", 5.0, 25.0),
    ("claude-opus-4-5", 5.0, 25.0),
    ("claude-sonnet-5-5", 2.0, 10.0),
    ("claude-sonnet-5", 2.0, 10.0),
    ("claude-sonnet-4-6", 3.0, 15.0),
    ("claude-haiku-5-5", 0.1, 0.5),
    ("claude-haiku-4-5", 1.0, 5.0),
];

const OPENAI: &[Price] = &[
    ("gpt-6.3-astra", 8.0, 40.0),
    ("gpt-6.2-astra", 8.0, 40.0),
    ("gpt-6.2-sol", 2.0, 10.0),
    ("gpt-6.1-sol", 2.0, 10.0),
    ("gpt-6.1-terra", 1.0, 5.0),
    ("gpt-6-astra", 10.0, 50.0),
    ("gpt-6-sol", 2.0, 10.0),
    ("gpt-6-luna", 0.1, 0.5),
    ("gpt-5.6-sol", 5.0, 30.0),
    ("gpt-5.6-terra", 2.0, 12.0),
    ("gpt-5.6-luna", 0.2, 1.2),
    ("gpt-5.5", 5.0, 30.0),
    ("gpt-5.4", 2.5, 15.0),
    ("gpt-5.4-mini", 0.75, 4.5),
    ("gpt-5.4-nano", 0.2, 1.25),
    ("gpt-5.2", 1.75, 14.0),
    ("gpt-5.1", 1.25, 10.0),
    ("gpt-4.1", 2.0, 8.0),
    ("gpt-4.1-mini", 0.4, 1.6),
    ("gpt-4o", 2.5, 10.0),
    ("gpt-4o-mini", 0.15, 0.6),
];

const GEMINI: &[Price] = &[
    ("gemini-4-carbon", 4.0, 20.0),
    ("gemini-4-neon", 3.0, 15.0),
    ("gemini-4-hydrogen", 1.5, 7.5),
    // The regular prices, which apply from 2027-01-01. Until then Google charges half,
    // so the estimate is too high.
    ("gemini-3.8-flash", 1.5, 7.5),
    ("gemini-3.6-flash", 1.5, 7.5),
];

/// The estimated cost in USD, or `None` if the model's price is not known.
/// Local models cost nothing.
pub fn cost_usd(provider: ProviderKind, model: &str, usage: &Usage) -> Option<f64> {
    let table = match provider {
        ProviderKind::Anthropic => ANTHROPIC,
        ProviderKind::OpenAi => OPENAI,
        ProviderKind::Gemini => GEMINI,
        ProviderKind::Ollama => return Some(0.0),
    };
    let model = without_date(model);
    let (_, input, output) = table.iter().find(|(name, ..)| *name == model)?;
    let cost = usage.input_tokens as f64 * input + usage.output_tokens as f64 * output;
    Some(cost / 1e6)
}

/// Drops a snapshot date: `-20251001` or `-2026-03-05`.
fn without_date(model: &str) -> &str {
    let dated = |len: usize, dashes: &[usize]| {
        let (name, date) = model.split_at_checked(model.len().checked_sub(len)?)?;
        let is_date = date.bytes().enumerate().all(|(i, b)| {
            if dashes.contains(&i) {
                b == b'-'
            } else {
                b.is_ascii_digit()
            }
        });
        is_date.then_some(name)
    };
    dated(9, &[0])
        .or_else(|| dated(11, &[0, 5, 8]))
        .unwrap_or(model)
}

#[cfg(test)]
mod tests {
    use super::*;

    const USAGE: Usage = Usage {
        input_tokens: 1_000_000,
        output_tokens: 100_000,
    };

    #[test]
    fn known_models_have_a_cost() {
        let cost = |kind, model| cost_usd(kind, model, &USAGE);
        assert_eq!(cost(ProviderKind::Anthropic, "claude-opus-5-5"), Some(6.0));
        assert_eq!(
            cost(ProviderKind::Anthropic, "claude-haiku-4-5-20251001"),
            Some(1.5)
        );
        assert_eq!(cost(ProviderKind::OpenAi, "gpt-5.4-2026-03-05"), Some(4.0));
        assert_eq!(cost(ProviderKind::Ollama, "anything"), Some(0.0));
    }

    #[test]
    fn unknown_models_are_not_guessed() {
        for model in ["gpt-5.4-pro", "gpt-99", "", "é"] {
            assert_eq!(cost_usd(ProviderKind::OpenAi, model, &USAGE), None);
        }
        // Another provider's model has no price here.
        assert_eq!(
            cost_usd(ProviderKind::Gemini, "claude-opus-5-5", &USAGE),
            None
        );
    }
}
