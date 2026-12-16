//! Layout of the app data directory (architecture.md, section 9).
//!
//! ```text
//! <root>/
//! ├── library.db
//! └── papers/<doc dir>/
//!     ├── source/
//!     ├── document.json
//!     └── assets/
//! ```
//!
//! `doc_id`s can come from MCP clients, so they are validated before being used
//! in a path: only ASCII letters, digits, `.`, `-` and `:`, no leading `.`.
//! `:` becomes `_` in the directory name (`sha256:ab12` → `sha256_ab12`), which
//! cannot collide because `_` is not allowed in IDs.

use std::path::{Path, PathBuf};

/// Longest accepted `doc_id`.
const MAX_DOC_ID_LEN: usize = 200;

/// A `doc_id` that cannot safely name a directory.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid doc_id {0:?}: use letters, digits, '.', '-' and ':' only")]
pub struct InvalidDocId(pub String);

/// Checks that `doc_id` is safe to use in a path.
pub fn validate_doc_id(doc_id: &str) -> Result<(), InvalidDocId> {
    let ok = !doc_id.is_empty()
        && doc_id.len() <= MAX_DOC_ID_LEN
        && !doc_id.starts_with('.')
        && doc_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b':'));
    if ok {
        Ok(())
    } else {
        Err(InvalidDocId(doc_id.to_owned()))
    }
}

/// Paths inside the app data directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryPaths {
    root: PathBuf,
}

impl LibraryPaths {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The SQLite library database.
    pub fn database(&self) -> PathBuf {
        self.root.join("library.db")
    }

    /// The directory holding every LaTeX project.
    pub fn projects(&self) -> PathBuf {
        self.root.join("projects")
    }

    /// The directory holding every paper.
    pub fn papers(&self) -> PathBuf {
        self.root.join("papers")
    }

    /// The directory of one paper.
    pub fn paper_dir(&self, doc_id: &str) -> Result<PathBuf, InvalidDocId> {
        validate_doc_id(doc_id)?;
        Ok(self.papers().join(doc_id.replace(':', "_")))
    }

    /// The parsed Document of one paper.
    pub fn document(&self, doc_id: &str) -> Result<PathBuf, InvalidDocId> {
        Ok(self.paper_dir(doc_id)?.join("document.json"))
    }

    /// The original files (PDF, LaTeX) of one paper.
    pub fn source_dir(&self, doc_id: &str) -> Result<PathBuf, InvalidDocId> {
        Ok(self.paper_dir(doc_id)?.join("source"))
    }

    /// Where the units of a PDF paper sit on its pages (`crate::layout`).
    pub fn layout(&self, doc_id: &str) -> Result<PathBuf, InvalidDocId> {
        Ok(self.paper_dir(doc_id)?.join("layout.json"))
    }

    /// The images of one paper.
    pub fn assets_dir(&self, doc_id: &str) -> Result<PathBuf, InvalidDocId> {
        Ok(self.paper_dir(doc_id)?.join("assets"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_normal_ids() {
        for id in ["sha256:ab12", "arxiv:2401.01234v2", "a-b.c"] {
            assert_eq!(validate_doc_id(id), Ok(()), "{id}");
        }
    }

    #[test]
    fn rejects_ids_that_could_escape_the_directory() {
        for id in [
            "", "..", ".hidden", "../x", "a/b", r"a\b", "C:\\x", "a_b", "a b", "ä", "a\0",
        ] {
            assert!(validate_doc_id(id).is_err(), "{id:?}");
        }
        assert!(validate_doc_id(&"a".repeat(MAX_DOC_ID_LEN + 1)).is_err());
    }

    #[test]
    fn maps_colons_in_directory_names() {
        let paths = LibraryPaths::new("/data");
        let dir = paths
            .paper_dir("sha256:ab")
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(dir, Path::new("/data/papers/sha256_ab"));
        assert_eq!(
            paths
                .document("sha256:ab")
                .unwrap_or_else(|e| panic!("{e}")),
            Path::new("/data/papers/sha256_ab/document.json")
        );
    }
}
