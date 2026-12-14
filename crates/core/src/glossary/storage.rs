//! Glossary storage on the `glossary_terms` table.
//!
//! - The user adds, edits, approves, rejects and deletes terms.
//! - Agents and MCP clients only [`propose_term`]: the row is `pending` until the
//!   user decides. A proposal never changes an existing term.
//! - At most one approved entry exists per source term (case-insensitive); the
//!   database enforces it too, these functions report it as
//!   [`GlossaryError::AlreadyApproved`].

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::SqliteConnection;

use super::GlossaryTerm;
use crate::store::Store;

/// `proposed_by` value for terms the user entered.
pub const USER: &str = "user";

/// Review state of a term.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TermStatus {
    Approved,
    Pending,
    Rejected,
}

impl TermStatus {
    /// The value stored in the database.
    pub fn as_str(self) -> &'static str {
        match self {
            TermStatus::Approved => "approved",
            TermStatus::Pending => "pending",
            TermStatus::Rejected => "rejected",
        }
    }

    fn from_db(value: &str) -> Option<Self> {
        match value {
            "approved" => Some(TermStatus::Approved),
            "pending" => Some(TermStatus::Pending),
            "rejected" => Some(TermStatus::Rejected),
            _ => None,
        }
    }
}

/// A term as written by the user or proposed by an agent.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TermInput {
    /// The English term.
    pub source_term: String,
    /// The Vietnamese translation; required unless `keep_english` is set.
    #[serde(default)]
    pub target_term: Option<String>,
    /// Leave the term in English in translations.
    #[serde(default)]
    pub keep_english: bool,
    /// Why this translation, or when it applies.
    #[serde(default)]
    pub note: Option<String>,
}

impl TermInput {
    pub fn translated(source: impl Into<String>, target: impl Into<String>) -> Self {
        Self {
            source_term: source.into(),
            target_term: Some(target.into()),
            ..Self::default()
        }
    }

    pub fn keep_english(source: impl Into<String>) -> Self {
        Self {
            source_term: source.into(),
            keep_english: true,
            ..Self::default()
        }
    }

    /// Trims every field, turns blank optional fields into `None`, and checks that
    /// the term has a source and, unless kept in English, a target.
    fn normalized(&self) -> Result<Self, GlossaryError> {
        let blank_to_none = |v: &Option<String>| {
            v.as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        let term = Self {
            source_term: self.source_term.trim().to_owned(),
            target_term: blank_to_none(&self.target_term),
            keep_english: self.keep_english,
            note: blank_to_none(&self.note),
        };
        if term.source_term.is_empty() {
            return Err(GlossaryError::Invalid("source_term is empty"));
        }
        if !term.keep_english && term.target_term.is_none() {
            return Err(GlossaryError::Invalid(
                "target_term is required unless keep_english is set",
            ));
        }
        Ok(term)
    }
}

/// A row of `glossary_terms`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StoredTerm {
    pub id: i64,
    pub source_term: String,
    pub target_term: Option<String>,
    pub keep_english: bool,
    pub status: TermStatus,
    pub note: Option<String>,
    /// [`USER`], or the agent or tool that proposed the term.
    pub proposed_by: String,
    pub created_at: String,
    pub updated_at: String,
}

impl StoredTerm {
    /// The form the Translator uses.
    pub fn to_glossary_term(&self) -> GlossaryTerm {
        GlossaryTerm {
            source_term: self.source_term.clone(),
            target_term: self.target_term.clone(),
            keep_english: self.keep_english,
        }
    }
}

/// Errors from glossary storage.
#[derive(Debug, thiserror::Error)]
pub enum GlossaryError {
    #[error("invalid term: {0}")]
    Invalid(&'static str),
    #[error("glossary term {0} does not exist")]
    NotFound(i64),
    #[error("{source_term:?} already has an approved entry (id {existing_id})")]
    AlreadyApproved {
        source_term: String,
        existing_id: i64,
    },
    #[error("glossary term {id} is {status:?}; only pending terms can be {action}")]
    NotPending {
        id: i64,
        status: TermStatus,
        action: &'static str,
    },
    #[error("invalid value {0:?} in column status")]
    InvalidStatus(String),
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
}

/// What [`propose_term`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum ProposeOutcome {
    /// A new pending term was created.
    Proposed { id: i64 },
    /// An approved entry already exists for this source term; nothing was written.
    AlreadyApproved { id: i64 },
    /// The same proposal is already pending; nothing was written.
    AlreadyPending { id: i64 },
}

const COLUMNS: &str =
    "id, source_term, target_term, keep_english, status, note, proposed_by, created_at, updated_at";

type Row = (
    i64,
    String,
    Option<String>,
    bool,
    String,
    Option<String>,
    String,
    String,
    String,
);

fn from_row(row: Row) -> Result<StoredTerm, GlossaryError> {
    let (id, source_term, target_term, keep_english, status, note, proposed_by, created, updated) =
        row;
    Ok(StoredTerm {
        status: TermStatus::from_db(&status).ok_or(GlossaryError::InvalidStatus(status))?,
        id,
        source_term,
        target_term,
        keep_english,
        note,
        proposed_by,
        created_at: created,
        updated_at: updated,
    })
}

async fn fetch(conn: &mut SqliteConnection, id: i64) -> Result<StoredTerm, GlossaryError> {
    let row: Option<Row> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNS} FROM glossary_terms WHERE id = ?"
    )))
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?;
    from_row(row.ok_or(GlossaryError::NotFound(id))?)
}

/// The id of the approved entry for `source_term`, other than `except`.
async fn approved_id(
    conn: &mut SqliteConnection,
    source_term: &str,
    except: Option<i64>,
) -> Result<Option<i64>, GlossaryError> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM glossary_terms
         WHERE status = 'approved' AND source_term = ? COLLATE NOCASE AND id IS NOT ?",
    )
    .bind(source_term)
    .bind(except)
    .fetch_optional(&mut *conn)
    .await?)
}

async fn ensure_no_other_approved(
    conn: &mut SqliteConnection,
    source_term: &str,
    except: Option<i64>,
) -> Result<(), GlossaryError> {
    match approved_id(conn, source_term, except).await? {
        Some(existing_id) => Err(GlossaryError::AlreadyApproved {
            source_term: source_term.to_owned(),
            existing_id,
        }),
        None => Ok(()),
    }
}

async fn insert(
    conn: &mut SqliteConnection,
    term: &TermInput,
    status: TermStatus,
    proposed_by: &str,
) -> Result<i64, GlossaryError> {
    let result = sqlx::query(
        "INSERT INTO glossary_terms (source_term, target_term, keep_english, status, note, proposed_by)
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(&term.source_term)
    .bind(&term.target_term)
    .bind(term.keep_english)
    .bind(status.as_str())
    .bind(&term.note)
    .bind(proposed_by)
    .execute(&mut *conn)
    .await?;
    Ok(result.last_insert_rowid())
}

/// Adds a term entered by the user, approved immediately.
pub async fn add_term(store: &Store, input: &TermInput) -> Result<StoredTerm, GlossaryError> {
    let term = input.normalized()?;
    let mut tx = store.pool().begin().await?;
    ensure_no_other_approved(&mut tx, &term.source_term, None).await?;
    let id = insert(&mut tx, &term, TermStatus::Approved, USER).await?;
    let stored = fetch(&mut tx, id).await?;
    tx.commit().await?;
    Ok(stored)
}

/// Records an agent's or MCP client's proposal as a `pending` term.
///
/// Never modifies existing terms. Skips the proposal when the term is already
/// approved, or when an identical proposal is already pending.
pub async fn propose_term(
    store: &Store,
    input: &TermInput,
    proposed_by: &str,
) -> Result<ProposeOutcome, GlossaryError> {
    let term = input.normalized()?;
    let proposed_by = proposed_by.trim();
    if proposed_by.is_empty() || proposed_by.eq_ignore_ascii_case(USER) {
        return Err(GlossaryError::Invalid(
            "proposed_by must name the proposing agent or tool",
        ));
    }
    let mut tx = store.pool().begin().await?;
    if let Some(id) = approved_id(&mut tx, &term.source_term, None).await? {
        return Ok(ProposeOutcome::AlreadyApproved { id });
    }
    let pending: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM glossary_terms
         WHERE status = 'pending' AND source_term = ? COLLATE NOCASE
           AND target_term IS ? AND keep_english = ?",
    )
    .bind(&term.source_term)
    .bind(&term.target_term)
    .bind(term.keep_english)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(id) = pending {
        return Ok(ProposeOutcome::AlreadyPending { id });
    }
    let id = insert(&mut tx, &term, TermStatus::Pending, proposed_by).await?;
    tx.commit().await?;
    Ok(ProposeOutcome::Proposed { id })
}

async fn set_status(
    store: &Store,
    id: i64,
    status: TermStatus,
    action: &'static str,
) -> Result<StoredTerm, GlossaryError> {
    let mut tx = store.pool().begin().await?;
    let current = fetch(&mut tx, id).await?;
    if current.status != TermStatus::Pending {
        return Err(GlossaryError::NotPending {
            id,
            status: current.status,
            action,
        });
    }
    if status == TermStatus::Approved {
        ensure_no_other_approved(&mut tx, &current.source_term, Some(id)).await?;
    }
    sqlx::query(
        "UPDATE glossary_terms SET status = ?, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
         WHERE id = ?",
    )
    .bind(status.as_str())
    .bind(id)
    .execute(&mut *tx)
    .await?;
    let stored = fetch(&mut tx, id).await?;
    tx.commit().await?;
    Ok(stored)
}

/// The user approves a pending term.
pub async fn approve_term(store: &Store, id: i64) -> Result<StoredTerm, GlossaryError> {
    set_status(store, id, TermStatus::Approved, "approved").await
}

/// The user rejects a pending term. The row is kept so the same proposal can be recognized.
pub async fn reject_term(store: &Store, id: i64) -> Result<StoredTerm, GlossaryError> {
    set_status(store, id, TermStatus::Rejected, "rejected").await
}

/// The user edits a term. Its status does not change.
pub async fn update_term(
    store: &Store,
    id: i64,
    input: &TermInput,
) -> Result<StoredTerm, GlossaryError> {
    let term = input.normalized()?;
    let mut tx = store.pool().begin().await?;
    let current = fetch(&mut tx, id).await?;
    if current.status == TermStatus::Approved {
        ensure_no_other_approved(&mut tx, &term.source_term, Some(id)).await?;
    }
    sqlx::query(
        "UPDATE glossary_terms
         SET source_term = ?, target_term = ?, keep_english = ?, note = ?,
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
         WHERE id = ?",
    )
    .bind(&term.source_term)
    .bind(&term.target_term)
    .bind(term.keep_english)
    .bind(&term.note)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    let stored = fetch(&mut tx, id).await?;
    tx.commit().await?;
    Ok(stored)
}

/// The user deletes a term.
pub async fn delete_term(store: &Store, id: i64) -> Result<(), GlossaryError> {
    let result = sqlx::query("DELETE FROM glossary_terms WHERE id = ?")
        .bind(id)
        .execute(store.pool())
        .await?;
    if result.rows_affected() == 0 {
        return Err(GlossaryError::NotFound(id));
    }
    Ok(())
}

/// One term by id.
pub async fn get_term(store: &Store, id: i64) -> Result<StoredTerm, GlossaryError> {
    let mut conn = store.pool().acquire().await?;
    fetch(&mut conn, id).await
}

/// Terms, optionally only those with `status`, sorted by source term.
pub async fn list_terms(
    store: &Store,
    status: Option<TermStatus>,
) -> Result<Vec<StoredTerm>, GlossaryError> {
    let rows: Vec<Row> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNS} FROM glossary_terms
         WHERE ? IS NULL OR status = ?
         ORDER BY source_term COLLATE NOCASE, id"
    )))
    .bind(status.map(TermStatus::as_str))
    .bind(status.map(TermStatus::as_str))
    .fetch_all(store.pool())
    .await?;
    rows.into_iter().map(from_row).collect()
}

/// The approved terms, as given to the Translator.
pub async fn approved_terms(store: &Store) -> Result<Vec<GlossaryTerm>, GlossaryError> {
    Ok(list_terms(store, Some(TermStatus::Approved))
        .await?
        .iter()
        .map(StoredTerm::to_glossary_term)
        .collect())
}
