//! Translations a person or an external agent writes, and the ones a re-import set aside.
//!
//! A human or agent translation is checked against the block's stored source text, so its
//! `⟦…⟧` placeholders survive any editor. An agent translation never replaces a human one. It replaces a human translation only if
//! the caller shows which one the user saw and chose to replace ([`HumanTranslation::replaces`]).
//!
//! Set-aside translations (`outdated_translations`) can be listed, dropped, or reused on
//! another block: [`Library::reuse_draft`] renumbers their placeholders for that block, and
//! saving with [`HumanTranslation::from_set_aside`] removes the set-aside row in the same
//! transaction.

use std::collections::{BTreeMap, BTreeSet};

use schemars::JsonSchema;
use serde::Serialize;

use crate::carry_over;
use crate::library::{Library, LibraryError, StoredTranslation, json_column, stored_translation};
use crate::placeholder::{self, PlaceholderId, PlaceholderIssue};
use crate::schema::Placeholder;
use crate::store::Store;
use crate::translation::TranslationOrigin;

/// A translation the user wrote, to store.
#[derive(Debug, Clone, Copy)]
pub struct HumanTranslation<'a> {
    pub doc_id: &'a str,
    pub block_id: &'a str,
    pub text: &'a str,
    /// The current human text the user saw and chose to replace; `None` if none was shown.
    pub replaces: Option<&'a str>,
    /// A set-aside row this text comes from; deleted in the same transaction on success.
    pub from_set_aside: Option<i64>,
}

/// What [`save_human_translation`] did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum HumanSave {
    Saved,
    /// The block has a human translation other than `replaces`; nothing changed.
    KeptHuman {
        current: String,
    },
    /// The text breaks the block's placeholders; nothing changed.
    Rejected {
        issues: Vec<PlaceholderIssue>,
    },
    /// Empty or whitespace only; nothing changed.
    Empty,
}

/// Stores a translation the user wrote as the block's current one (`origin = human`,
/// `status = ok`) and records a revision, unless the text and origin are unchanged.
///
/// Takes no lock beyond its own transaction: a translation run may be writing other blocks
/// of the section meanwhile. A machine translation is replaced without asking; a human one
/// only if it is the text in `replaces`.
pub async fn save_human_translation(
    store: &Store,
    t: &HumanTranslation<'_>,
) -> Result<HumanSave, LibraryError> {
    if t.text.trim().is_empty() {
        return Ok(HumanSave::Empty);
    }
    let mut tx = store.pool().begin().await?;
    let source = block_source(&mut tx, t.doc_id, t.block_id).await?;
    if let Some(id) = t.from_set_aside {
        let found: Option<(i64,)> =
            sqlx::query_as("SELECT id FROM outdated_translations WHERE doc_id = ? AND id = ?")
                .bind(t.doc_id)
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?;
        if found.is_none() {
            return Err(LibraryError::SetAsideNotFound {
                doc_id: t.doc_id.to_owned(),
                id,
            });
        }
    }
    let current: Option<(String, String)> =
        sqlx::query_as("SELECT text, origin FROM translations WHERE doc_id = ? AND block_id = ?")
            .bind(t.doc_id)
            .bind(t.block_id)
            .fetch_optional(&mut *tx)
            .await?;
    if let Some((text, origin)) = &current {
        if origin == TranslationOrigin::Human.as_str() && t.replaces != Some(text.as_str()) {
            return Ok(HumanSave::KeptHuman {
                current: text.clone(),
            });
        }
    }
    let issues = placeholder::check(&source, t.text);
    if !issues.is_empty() {
        return Ok(HumanSave::Rejected { issues });
    }

    sqlx::query(
        "INSERT INTO translations (doc_id, block_id, text, origin, model, prompt_version, mode, status)
         VALUES (?, ?, ?, 'human', NULL, NULL, NULL, 'ok')
         ON CONFLICT (doc_id, block_id) DO UPDATE SET
             text = excluded.text,
             origin = excluded.origin,
             model = NULL,
             prompt_version = NULL,
             mode = NULL,
             status = excluded.status,
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')",
    )
    .bind(t.doc_id)
    .bind(t.block_id)
    .bind(t.text)
    .execute(&mut *tx)
    .await?;
    let unchanged = current.as_ref().is_some_and(|(text, origin)| {
        text == t.text && origin == TranslationOrigin::Human.as_str()
    });
    if !unchanged {
        sqlx::query(
            "INSERT INTO revisions (doc_id, block_id, text, origin) VALUES (?, ?, ?, 'human')",
        )
        .bind(t.doc_id)
        .bind(t.block_id)
        .bind(t.text)
        .execute(&mut *tx)
        .await?;
    }
    if let Some(id) = t.from_set_aside {
        sqlx::query("DELETE FROM outdated_translations WHERE doc_id = ? AND id = ?")
            .bind(t.doc_id)
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(HumanSave::Saved)
}

/// Keeps the original words of a figure label (`kept`), or translates it again.
///
/// Keeping stores the source text as the user's own translation, so no agent replaces it
/// and a re-import carries it along ([`crate::labels::is_kept`]). The translation it
/// replaces stays in `revisions`; translating again brings back the latest one that is not
/// the source text, or leaves the label untranslated if there is none. Nothing changes
/// when the label is already as asked. Units that are not figure labels are refused
/// ([`LibraryError::NotTranslatable`]).
pub async fn set_label_kept(
    store: &Store,
    doc_id: &str,
    label_id: &str,
    kept: bool,
) -> Result<(), LibraryError> {
    let mut tx = store.pool().begin().await?;
    let source = block_source(&mut tx, doc_id, label_id).await?;
    let (block_type,): (String,) =
        sqlx::query_as("SELECT block_type FROM blocks WHERE doc_id = ? AND block_id = ?")
            .bind(doc_id)
            .bind(label_id)
            .fetch_one(&mut *tx)
            .await?;
    if block_type != "figure_label" {
        return Err(LibraryError::NotTranslatable {
            doc_id: doc_id.to_owned(),
            block_id: label_id.to_owned(),
        });
    }
    let current: Option<(String, String)> =
        sqlx::query_as("SELECT text, origin FROM translations WHERE doc_id = ? AND block_id = ?")
            .bind(doc_id)
            .bind(label_id)
            .fetch_optional(&mut *tx)
            .await?;
    let is_kept = current.as_ref().is_some_and(|(text, origin)| {
        origin == TranslationOrigin::Human.as_str() && text.trim() == source.trim()
    });
    if is_kept == kept {
        return Ok(());
    }
    let next = if kept {
        Some((source, TranslationOrigin::Human.as_str().to_owned()))
    } else {
        sqlx::query_as::<_, (String, String)>(
            "SELECT text, origin FROM revisions
             WHERE doc_id = ? AND block_id = ? AND trim(text) <> trim(?)
             ORDER BY id DESC LIMIT 1",
        )
        .bind(doc_id)
        .bind(label_id)
        .bind(&source)
        .fetch_optional(&mut *tx)
        .await?
    };
    let Some((text, origin)) = next else {
        sqlx::query("DELETE FROM translations WHERE doc_id = ? AND block_id = ?")
            .bind(doc_id)
            .bind(label_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        return Ok(());
    };
    sqlx::query(
        "INSERT INTO translations (doc_id, block_id, text, origin, model, prompt_version, mode, status)
         VALUES (?, ?, ?, ?, NULL, NULL, NULL, 'ok')
         ON CONFLICT (doc_id, block_id) DO UPDATE SET
             text = excluded.text,
             origin = excluded.origin,
             model = NULL,
             prompt_version = NULL,
             mode = NULL,
             status = excluded.status,
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')",
    )
    .bind(doc_id)
    .bind(label_id)
    .bind(&text)
    .bind(&origin)
    .execute(&mut *tx)
    .await?;
    sqlx::query("INSERT INTO revisions (doc_id, block_id, text, origin) VALUES (?, ?, ?, ?)")
        .bind(doc_id)
        .bind(label_id)
        .bind(&text)
        .bind(&origin)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// A translation an external agent wrote (an MCP client translating with its own model),
/// to store.
#[derive(Debug, Clone, Copy)]
pub struct AgentTranslation<'a> {
    pub doc_id: &'a str,
    pub block_id: &'a str,
    pub text: &'a str,
    /// Who wrote it, stored as the translation's `model`, e.g. `mcp:claude-code`.
    pub model: &'a str,
    /// Also replace an existing machine translation. A human one is never replaced.
    pub replace_machine: bool,
}

/// What [`save_agent_translation`] did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum AgentSave {
    Saved,
    /// The block has a human translation; nothing changed.
    KeptHuman,
    /// The block has a machine translation and replacing it was not asked for; nothing changed.
    KeptMachine,
    /// The text breaks the block's placeholders; nothing changed.
    Rejected {
        issues: Vec<PlaceholderIssue>,
    },
    /// Empty or whitespace only; nothing changed.
    Empty,
}

/// Stores a translation an external agent wrote as the block's current one
/// (`origin = machine`, `status = ok`, no prompt version or mode) and records a revision,
/// unless the text is unchanged.
///
/// The text gets the placeholder check a model's answer gets; equation and code blocks are
/// refused ([`LibraryError::NotTranslatable`]). A human translation is never replaced, a
/// machine one only with [`AgentTranslation::replace_machine`].
pub async fn save_agent_translation(
    store: &Store,
    t: &AgentTranslation<'_>,
) -> Result<AgentSave, LibraryError> {
    if t.text.trim().is_empty() {
        return Ok(AgentSave::Empty);
    }
    let mut tx = store.pool().begin().await?;
    let source = block_source(&mut tx, t.doc_id, t.block_id).await?;
    let current: Option<(String, String)> =
        sqlx::query_as("SELECT text, origin FROM translations WHERE doc_id = ? AND block_id = ?")
            .bind(t.doc_id)
            .bind(t.block_id)
            .fetch_optional(&mut *tx)
            .await?;
    match current.as_ref().map(|(_, origin)| origin.as_str()) {
        Some(origin) if origin == TranslationOrigin::Human.as_str() => {
            return Ok(AgentSave::KeptHuman);
        }
        Some(_) if !t.replace_machine => return Ok(AgentSave::KeptMachine),
        _ => {}
    }
    let issues = placeholder::check(&source, t.text);
    if !issues.is_empty() {
        return Ok(AgentSave::Rejected { issues });
    }

    sqlx::query(
        "INSERT INTO translations (doc_id, block_id, text, origin, model, prompt_version, mode, status)
         VALUES (?, ?, ?, 'machine', ?, NULL, NULL, 'ok')
         ON CONFLICT (doc_id, block_id) DO UPDATE SET
             text = excluded.text,
             origin = excluded.origin,
             model = excluded.model,
             prompt_version = NULL,
             mode = NULL,
             status = excluded.status,
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')",
    )
    .bind(t.doc_id)
    .bind(t.block_id)
    .bind(t.text)
    .bind(t.model)
    .execute(&mut *tx)
    .await?;
    let unchanged = current.as_ref().is_some_and(|(text, _)| text == t.text);
    if !unchanged {
        sqlx::query(
            "INSERT INTO revisions (doc_id, block_id, text, origin) VALUES (?, ?, ?, 'machine')",
        )
        .bind(t.doc_id)
        .bind(t.block_id)
        .bind(t.text)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(AgentSave::Saved)
}

/// The stored source text of a translatable unit.
async fn block_source(
    tx: &mut sqlx::SqliteConnection,
    doc_id: &str,
    block_id: &str,
) -> Result<String, LibraryError> {
    let source: Option<(Option<String>,)> = sqlx::query_as(
        "SELECT source_text FROM blocks WHERE doc_id = ? AND block_id = ? AND position >= 0",
    )
    .bind(doc_id)
    .bind(block_id)
    .fetch_optional(&mut *tx)
    .await?;
    match source {
        None => Err(LibraryError::BlockNotFound {
            doc_id: doc_id.to_owned(),
            block_id: block_id.to_owned(),
        }),
        Some((None,)) => Err(LibraryError::NotTranslatable {
            doc_id: doc_id.to_owned(),
            block_id: block_id.to_owned(),
        }),
        Some((Some(source),)) => Ok(source),
    }
}

/// A translation a re-import set aside, as the UI shows it.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct SetAside {
    pub id: i64,
    /// The block it was attached to; the ID may hold another text now.
    pub block_id: String,
    /// The section that now holds a translatable unit with `block_id`, if any: where to start
    /// looking for the block to reuse it on.
    pub section_id: Option<String>,
    /// The source text it was made from.
    pub source_text: String,
    pub translation: StoredTranslation,
    /// What the `⟦…⟧` tokens in these texts stood for.
    pub placeholders: BTreeMap<String, Placeholder>,
    /// As in `SectionView::placeholder_text`, citations numbered by the current reference list.
    pub placeholder_text: BTreeMap<String, String>,
    pub created_at: String,
}

/// Deletes a set-aside translation and its revisions. Deleting one that is gone is not an error.
pub async fn drop_set_aside(store: &Store, doc_id: &str, id: i64) -> Result<(), LibraryError> {
    sqlx::query("DELETE FROM outdated_translations WHERE doc_id = ? AND id = ?")
        .bind(doc_id)
        .bind(id)
        .execute(store.pool())
        .await?;
    Ok(())
}

/// The text and placeholders of one set-aside row.
async fn set_aside_row(
    store: &Store,
    doc_id: &str,
    id: i64,
) -> Result<(String, BTreeMap<String, Placeholder>), LibraryError> {
    let row = sqlx::query(
        "SELECT text, placeholders_json FROM outdated_translations WHERE doc_id = ? AND id = ?",
    )
    .bind(doc_id)
    .bind(id)
    .fetch_optional(store.pool())
    .await?
    .ok_or_else(|| LibraryError::SetAsideNotFound {
        doc_id: doc_id.to_owned(),
        id,
    })?;
    use sqlx::Row;
    Ok((
        row.try_get("text")?,
        json_column(&row, "placeholders_json")?,
    ))
}

impl Library {
    /// The translations of a paper that re-imports set aside, oldest first.
    pub async fn set_aside(&self, doc_id: &str) -> Result<Vec<SetAside>, LibraryError> {
        use sqlx::Row;
        let doc = self.load_document(doc_id).await?;
        let numbers = crate::export::citation_numbers(&doc);
        let rows = sqlx::query(
            "SELECT o.id, o.block_id, b.section_id, o.source_text, o.placeholders_json,
                    o.text, o.origin, o.model, o.prompt_version, o.mode, o.status, o.created_at
             FROM outdated_translations o
             LEFT JOIN blocks b ON b.doc_id = o.doc_id AND b.block_id = o.block_id
                  AND b.position >= 0 AND b.source_text IS NOT NULL
             WHERE o.doc_id = ? ORDER BY o.id",
        )
        .bind(doc_id)
        .fetch_all(self.store().pool())
        .await?;
        rows.iter()
            .map(|row| {
                let placeholders: BTreeMap<String, Placeholder> =
                    json_column(row, "placeholders_json")?;
                let placeholder_text = placeholders
                    .iter()
                    .filter_map(|(id, p)| {
                        crate::export::placeholder_text(p, &numbers).map(|t| (id.clone(), t))
                    })
                    .collect();
                Ok(SetAside {
                    id: row.try_get("id")?,
                    block_id: row.try_get("block_id")?,
                    section_id: row.try_get("section_id")?,
                    source_text: row.try_get("source_text")?,
                    translation: stored_translation((
                        row.try_get("text")?,
                        row.try_get("origin")?,
                        row.try_get("model")?,
                        row.try_get("prompt_version")?,
                        row.try_get("mode")?,
                        row.try_get("status")?,
                    ))?,
                    placeholders,
                    placeholder_text,
                    created_at: row.try_get("created_at")?,
                })
            })
            .collect()
    }

    /// A set-aside translation prepared for `block_id`: its placeholders renumbered to the
    /// tokens with the same content in that block's source text; tokens the block does not
    /// have are removed. The user finishes it in the editor; nothing is stored here.
    pub async fn reuse_draft(
        &self,
        doc_id: &str,
        set_aside_id: i64,
        block_id: &str,
    ) -> Result<String, LibraryError> {
        let (text, old) = set_aside_row(self.store(), doc_id, set_aside_id).await?;
        let source: Option<(Option<String>,)> = sqlx::query_as(
            "SELECT source_text FROM blocks WHERE doc_id = ? AND block_id = ? AND position >= 0",
        )
        .bind(doc_id)
        .bind(block_id)
        .fetch_optional(self.store().pool())
        .await?;
        let source = match source {
            None => {
                return Err(LibraryError::BlockNotFound {
                    doc_id: doc_id.to_owned(),
                    block_id: block_id.to_owned(),
                });
            }
            Some((None,)) => {
                return Err(LibraryError::NotTranslatable {
                    doc_id: doc_id.to_owned(),
                    block_id: block_id.to_owned(),
                });
            }
            Some((Some(source),)) => source,
        };
        let doc = self.load_document(doc_id).await?;
        let numbers = carry_over::new_numbers(&old, &doc.placeholders);
        let known = drop_tokens(&text, |id| numbers.contains_key(&id.to_string()));
        let renumbered = placeholder::renumber(&known, &numbers);
        let wanted: BTreeSet<PlaceholderId> = placeholder::tokens(&source).into_iter().collect();
        Ok(drop_tokens(&renumbered, |id| wanted.contains(id)))
    }
}

/// `text` without the tokens `keep` refuses. A space left before another space, punctuation or
/// the end of the text goes with the token.
fn drop_tokens(text: &str, keep: impl Fn(&PlaceholderId) -> bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    for id in placeholder::tokens(text) {
        let token = id.token();
        // `tokens` lists the tokens in order of appearance.
        let Some((before, after)) = rest.split_once(&token) else {
            continue;
        };
        out.push_str(before);
        if keep(&id) {
            out.push_str(&token);
        } else if out.ends_with(' ')
            && (after.is_empty() || after.starts_with([' ', '.', ',', ';', ':', ')', '!', '?']))
        {
            out.pop();
        }
        rest = after;
    }
    out.push_str(rest);
    out
}
