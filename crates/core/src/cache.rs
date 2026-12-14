//! Caches (architecture.md, sections 5.1, 5.2 and 9).
//!
//! - Translation cache. Key: `sha256(source_text, glossary_snapshot_hash, model_id,
//!   prompt_version, mode)`. Fields are length-prefixed before hashing, so no two
//!   different inputs share a key. Only translations that passed every check are cached.
//! - Parse cache: a parser's output (Document and warnings as JSON) for one source
//!   file, keyed by the file hash, the parser name and its version.

use sha2::{Digest, Sha256};

use crate::store::Store;
use crate::translation::TranslationMode;

/// Lowercase hex SHA-256 of `fields`, each prefixed with its byte length.
pub fn hash_fields(fields: &[&[u8]]) -> String {
    let mut hasher = Sha256::new();
    for field in fields {
        hasher.update((field.len() as u64).to_le_bytes());
        hasher.update(field);
    }
    to_hex(&hasher.finalize())
}

fn to_hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(char::from(DIGITS[usize::from(b >> 4)]));
        out.push(char::from(DIGITS[usize::from(b & 0x0f)]));
    }
    out
}

/// Everything a cached translation depends on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TranslationKeyParts<'a> {
    pub source_text: &'a str,
    /// From [`crate::glossary::snapshot_hash`] over the terms sent with the block.
    pub glossary_snapshot_hash: &'a str,
    pub model_id: &'a str,
    pub prompt_version: &'a str,
    pub mode: TranslationMode,
}

impl TranslationKeyParts<'_> {
    /// The `translation_cache.cache_key` value.
    pub fn key(&self) -> String {
        hash_fields(&[
            self.source_text.as_bytes(),
            self.glossary_snapshot_hash.as_bytes(),
            self.model_id.as_bytes(),
            self.prompt_version.as_bytes(),
            self.mode.as_str().as_bytes(),
        ])
    }
}

/// The cached translation for `key`, if any.
pub async fn get_translation(store: &Store, key: &str) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT text FROM translation_cache WHERE cache_key = ?")
        .bind(key)
        .fetch_optional(store.pool())
        .await
}

/// Stores a validated translation under `key`, replacing any previous entry.
pub async fn put_translation(store: &Store, key: &str, text: &str) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO translation_cache (cache_key, text) VALUES (?, ?)
         ON CONFLICT (cache_key) DO UPDATE SET text = excluded.text,
             created_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')",
    )
    .bind(key)
    .bind(text)
    .execute(store.pool())
    .await?;
    Ok(())
}

/// Identifies one parse result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParseKey<'a> {
    /// Hash of the source download (the hex part of the `doc_id`).
    pub file_sha256: &'a str,
    /// Parser name, e.g. `latex`.
    pub parser: &'a str,
    /// Parser version; include anything that changes the output, such as the schema version.
    pub parser_version: &'a str,
}

/// A cached parse result, as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachedParse {
    pub document_json: String,
    pub warnings_json: String,
}

/// The cached parse result for `key`, if any.
pub async fn get_parse(
    store: &Store,
    key: &ParseKey<'_>,
) -> Result<Option<CachedParse>, sqlx::Error> {
    let row: Option<(String, String)> = sqlx::query_as(
        "SELECT document_json, warnings_json FROM parse_cache
         WHERE file_sha256 = ? AND parser = ? AND parser_version = ?",
    )
    .bind(key.file_sha256)
    .bind(key.parser)
    .bind(key.parser_version)
    .fetch_optional(store.pool())
    .await?;
    Ok(row.map(|(document_json, warnings_json)| CachedParse {
        document_json,
        warnings_json,
    }))
}

/// Stores a parse result under `key`, replacing any previous entry.
pub async fn put_parse(
    store: &Store,
    key: &ParseKey<'_>,
    parse: &CachedParse,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO parse_cache (file_sha256, parser, parser_version, document_json, warnings_json)
         VALUES (?, ?, ?, ?, ?)
         ON CONFLICT (file_sha256, parser, parser_version) DO UPDATE SET
             document_json = excluded.document_json,
             warnings_json = excluded.warnings_json,
             created_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')",
    )
    .bind(key.file_sha256)
    .bind(key.parser)
    .bind(key.parser_version)
    .bind(&parse.document_json)
    .bind(&parse.warnings_json)
    .execute(store.pool())
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_matches_known_vector() {
        // sha256 of 8 zero bytes (the length prefix of an empty field).
        assert_eq!(
            hash_fields(&[b""]),
            "af5570f5a1810b7af78caf4bc70a660f0df51e42baf91d4de5b2328de0e83dfc"
        );
    }

    #[test]
    fn length_prefix_prevents_ambiguity() {
        assert_ne!(hash_fields(&[b"ab", b"c"]), hash_fields(&[b"a", b"bc"]));
    }

    #[test]
    fn every_part_changes_the_key() {
        let base = TranslationKeyParts {
            source_text: "Hello ⟦M1⟧.",
            glossary_snapshot_hash: "g",
            model_id: "m",
            prompt_version: "1",
            mode: TranslationMode::Draft,
        };
        let variants = [
            TranslationKeyParts {
                source_text: "Hello ⟦M2⟧.",
                ..base
            },
            TranslationKeyParts {
                glossary_snapshot_hash: "h",
                ..base
            },
            TranslationKeyParts {
                model_id: "n",
                ..base
            },
            TranslationKeyParts {
                prompt_version: "2",
                ..base
            },
            TranslationKeyParts {
                mode: TranslationMode::Careful,
                ..base
            },
        ];
        for variant in variants {
            assert_ne!(variant.key(), base.key(), "{variant:?}");
        }
        assert_eq!(base.key(), base.key());
    }
}
