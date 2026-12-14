//! Translation vocabulary shared by the pipeline, the agents and the database.
//!
//! The string forms match the `CHECK` constraints of the `translations` table.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// How carefully a block is translated (architecture.md, section 5.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TranslationMode {
    /// Cheap or local model, no Reviewer.
    Draft,
    /// Strong model, goes through the Reviewer.
    Careful,
}

impl TranslationMode {
    /// The value stored in the database and used in cache keys.
    pub fn as_str(self) -> &'static str {
        match self {
            TranslationMode::Draft => "draft",
            TranslationMode::Careful => "careful",
        }
    }
}

/// Whether a translation can be shown as-is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TranslationStatus {
    Ok,
    /// Automatic checks failed; a person must look at it.
    NeedsReview,
}

impl TranslationStatus {
    /// The value stored in the database.
    pub fn as_str(self) -> &'static str {
        match self {
            TranslationStatus::Ok => "ok",
            TranslationStatus::NeedsReview => "needs_review",
        }
    }
}

/// Who wrote a translation. `Human` translations are never overwritten without
/// the user's confirmation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TranslationOrigin {
    Machine,
    Human,
}

impl TranslationOrigin {
    /// The value stored in the database.
    pub fn as_str(self) -> &'static str {
        match self {
            TranslationOrigin::Machine => "machine",
            TranslationOrigin::Human => "human",
        }
    }

    /// Parses the database value.
    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "machine" => Some(TranslationOrigin::Machine),
            "human" => Some(TranslationOrigin::Human),
            _ => None,
        }
    }
}

impl TranslationMode {
    /// Parses the database value.
    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "draft" => Some(TranslationMode::Draft),
            "careful" => Some(TranslationMode::Careful),
            _ => None,
        }
    }
}

impl TranslationStatus {
    /// Parses the database value.
    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "ok" => Some(TranslationStatus::Ok),
            "needs_review" => Some(TranslationStatus::NeedsReview),
            _ => None,
        }
    }
}
