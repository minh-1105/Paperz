//! Keeps translations with their text when a paper is imported again.
//!
//! Block IDs are positions (`s3.b2`) and placeholder numbers run over the whole
//! paper, so a better parse of the same source can shift both. Units are therefore
//! matched by content: the source text with its placeholders' values in place of
//! their numbers. A translation whose text is found again moves to the new ID and
//! gets the new placeholder numbers; one whose text is gone is set aside in
//! `outdated_translations`.

use std::collections::{BTreeMap, HashMap, VecDeque};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::SqliteConnection;

use crate::placeholder;
use crate::schema::{Document, Placeholder, PlaceholderKind};

type Placeholders = BTreeMap<String, Placeholder>;

/// What a re-import did to the paper's translations.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct CarryOver {
    /// Translations that followed their text to another block ID.
    pub moved: usize,
    /// Translations whose source text is gone or changed; set aside, not deleted.
    pub outdated: usize,
}

/// One earlier version of a translation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Revision {
    pub text: String,
    pub origin: String,
    pub created_at: String,
}

/// A stored translation and the source text it was made from.
struct Carried {
    block_id: String,
    source: String,
    text: String,
}

/// Moves or sets aside the translations of `doc.doc_id`. Call it in the
/// transaction that then rewrites the block rows, and call [`finish`] after that.
pub(crate) async fn prepare(
    tx: &mut SqliteConnection,
    doc: &Document,
    old_placeholders: &Placeholders,
) -> Result<CarryOver, sqlx::Error> {
    let carried: Vec<Carried> = sqlx::query_as::<_, (String, Option<String>, String)>(
        "SELECT b.block_id, b.source_text, t.text
         FROM translations t
         JOIN blocks b ON b.doc_id = t.doc_id AND b.block_id = t.block_id
         WHERE t.doc_id = ? ORDER BY b.position, b.block_id",
    )
    .bind(&doc.doc_id)
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .map(|(block_id, source, text)| Carried {
        block_id,
        source: source.unwrap_or_default(),
        text,
    })
    .collect();
    let mut result = CarryOver::default();
    if carried.is_empty() {
        return Ok(result);
    }

    // Rows point at blocks that do not exist yet until the block rows are written.
    sqlx::query("PRAGMA defer_foreign_keys = ON")
        .execute(&mut *tx)
        .await?;
    let targets = targets(&carried, doc, old_placeholders);
    let numbers = new_numbers(old_placeholders, &doc.placeholders);
    for (old, target) in carried.iter().zip(targets) {
        match target {
            Some(target) => {
                if target != old.block_id {
                    result.moved += 1;
                }
                relocate(tx, &doc.doc_id, old, &target, &numbers).await?;
            }
            None => {
                result.outdated += 1;
                set_aside(tx, &doc.doc_id, old, old_placeholders).await?;
            }
        }
    }
    Ok(result)
}

/// Gives relocated rows their final IDs, once the block rows are written.
pub(crate) async fn finish(tx: &mut SqliteConnection, doc_id: &str) -> Result<(), sqlx::Error> {
    for update in [
        "UPDATE translations SET block_id = substr(block_id, 2)
         WHERE doc_id = ? AND block_id LIKE '~%'",
        "UPDATE revisions SET block_id = substr(block_id, 2)
         WHERE doc_id = ? AND block_id LIKE '~%'",
    ] {
        sqlx::query(update).bind(doc_id).execute(&mut *tx).await?;
    }
    Ok(())
}

/// The new block ID for each translation, or `None` if its text is gone.
///
/// A unit that kept both ID and content stays. Others take the first unit with the
/// same content that is still free, so repeated texts keep their order.
fn targets(carried: &[Carried], doc: &Document, old: &Placeholders) -> Vec<Option<String>> {
    let mut free: HashMap<String, VecDeque<String>> = HashMap::new();
    for (id, text) in units(doc) {
        free.entry(content_key(text, &doc.placeholders))
            .or_default()
            .push_back(id);
    }
    let keys: Vec<String> = carried
        .iter()
        .map(|c| content_key(&c.source, old))
        .collect();
    let mut targets: Vec<Option<String>> = carried
        .iter()
        .zip(&keys)
        .map(|(c, key)| {
            let ids = free.get_mut(key)?;
            let at = ids.iter().position(|id| *id == c.block_id)?;
            ids.remove(at)
        })
        .collect();
    for (target, key) in targets.iter_mut().zip(&keys) {
        if target.is_none() {
            *target = free.get_mut(key).and_then(VecDeque::pop_front);
        }
    }
    targets
}

/// Every translatable unit of `doc` with its ID, in reading order.
fn units(doc: &Document) -> impl Iterator<Item = (String, &str)> {
    doc.sections.iter().flat_map(|section| {
        let heading = section
            .translatable_heading()
            .map(|text| (section.heading_id(), text));
        let blocks = section.blocks.iter().flat_map(|b| {
            let own = b.translatable_text().map(|text| (b.id().to_owned(), text));
            let labels = b.labels().iter().map(|l| (l.id.clone(), l.text.as_str()));
            own.into_iter().chain(labels)
        });
        heading.into_iter().chain(blocks)
    })
}

/// `text` with what its placeholders stand for, so that equal keys mean equal
/// content whatever the numbering. JSON keeps text and values apart.
fn content_key(text: &str, placeholders: &Placeholders) -> String {
    let mut rest = text;
    let mut parts = Vec::new();
    for id in placeholder::tokens(text) {
        let token = id.token();
        // `tokens` lists the tokens in order of appearance.
        let Some((before, after)) = rest.split_once(&token) else {
            continue;
        };
        let value = placeholders.get(&id.to_string()).map(|p| &p.value);
        parts.push((before, Some(id.kind), value));
        rest = after;
    }
    parts.push((rest, None, None));
    serde_json::json!(parts).to_string()
}

/// For each old placeholder ID, the ID with the same content in the new table.
pub(crate) fn new_numbers(old: &Placeholders, new: &Placeholders) -> HashMap<String, String> {
    let by_content: HashMap<(PlaceholderKind, &str), &String> = new
        .iter()
        .map(|(id, p)| ((p.kind, p.value.as_str()), id))
        .collect();
    old.iter()
        .filter_map(|(id, p)| {
            let new_id = by_content.get(&(p.kind, p.value.as_str()))?;
            Some((id.clone(), (*new_id).clone()))
        })
        .collect()
}

/// Renumbers a translation and its revisions and points them at `target`.
async fn relocate(
    tx: &mut SqliteConnection,
    doc_id: &str,
    old: &Carried,
    target: &str,
    numbers: &HashMap<String, String>,
) -> Result<(), sqlx::Error> {
    let text = placeholder::renumber(&old.text, numbers);
    if target == old.block_id && text == old.text {
        return Ok(());
    }
    let revisions: Vec<(i64, String)> =
        sqlx::query_as("SELECT id, text FROM revisions WHERE doc_id = ? AND block_id = ?")
            .bind(doc_id)
            .bind(&old.block_id)
            .fetch_all(&mut *tx)
            .await?;
    for (id, text) in revisions {
        // `~` keeps them apart from rows still to be read under that ID.
        sqlx::query("UPDATE revisions SET block_id = '~' || ?, text = ? WHERE id = ?")
            .bind(target)
            .bind(placeholder::renumber(&text, numbers))
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query(
        "UPDATE translations SET block_id = '~' || ?, text = ? WHERE doc_id = ? AND block_id = ?",
    )
    .bind(target)
    .bind(text)
    .bind(doc_id)
    .bind(&old.block_id)
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// Moves a translation and its revisions to `outdated_translations`.
async fn set_aside(
    tx: &mut SqliteConnection,
    doc_id: &str,
    old: &Carried,
    placeholders: &Placeholders,
) -> Result<(), sqlx::Error> {
    let revisions: Vec<Revision> = sqlx::query_as::<_, (String, String, String)>(
        "SELECT text, origin, created_at FROM revisions
         WHERE doc_id = ? AND block_id = ? ORDER BY id",
    )
    .bind(doc_id)
    .bind(&old.block_id)
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .map(|(text, origin, created_at)| Revision {
        text,
        origin,
        created_at,
    })
    .collect();
    let used: Placeholders = [&old.source, &old.text]
        .into_iter()
        .chain(revisions.iter().map(|r| &r.text))
        .flat_map(|text| placeholder::tokens(text))
        .filter_map(|id| {
            let id = id.to_string();
            let placeholder = placeholders.get(&id)?.clone();
            Some((id, placeholder))
        })
        .collect();
    sqlx::query(
        "INSERT INTO outdated_translations
             (doc_id, block_id, source_text, placeholders_json, text, origin, model,
              prompt_version, mode, status, revisions_json)
         SELECT doc_id, block_id, ?, ?, text, origin, model, prompt_version, mode, status, ?
         FROM translations WHERE doc_id = ? AND block_id = ?",
    )
    .bind(&old.source)
    .bind(serde_json::json!(used).to_string())
    .bind(serde_json::json!(revisions).to_string())
    .bind(doc_id)
    .bind(&old.block_id)
    .execute(&mut *tx)
    .await?;
    for delete in [
        "DELETE FROM translations WHERE doc_id = ? AND block_id = ?",
        "DELETE FROM revisions WHERE doc_id = ? AND block_id = ?",
    ] {
        sqlx::query(delete)
            .bind(doc_id)
            .bind(&old.block_id)
            .execute(&mut *tx)
            .await?;
    }
    Ok(())
}
