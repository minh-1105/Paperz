//! Finds an English original and its Vietnamese translation in a folder, for the user to
//! confirm before both open as one pair project. The folder is only read.

use std::fs;
use std::path::{Path, PathBuf};

use paperz_core::projects::ProjectError;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::projects::{is_root_file, uncommented};

/// The `.tex` files a scan reads at most.
const MAX_READ: usize = 200;
/// The main files a scan lists at most.
const MAX_CANDIDATES: usize = 20;
/// The Vietnamese letters that make a text Vietnamese.
const MIN_VI_LETTERS: usize = 20;
/// Letters with a shape or tone of Vietnamese, in lower case.
const VI_LETTERS: &str = "ăâđêôơưạảấầẩẫậắằẳẵặẹẻẽếềểễệỉịọỏốồổỗộớờởỡợụủứừửữựỳỵỷỹ";

/// The language of a main file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TexLanguage {
    En,
    Vi,
}

/// A main file found in a scanned folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TexCandidate {
    /// Relative to the scanned folder, with `/`.
    pub path: String,
    /// Whether the PDF of the same name is beside it.
    pub has_pdf: bool,
    /// From the file's or its folder's name, else from its text; `None` when neither tells.
    pub language: Option<TexLanguage>,
}

/// What [`scan_folder`] found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FolderScan {
    /// The scanned folder, absolute.
    pub folder: String,
    /// The folder's own name, which names the pair project.
    pub name: String,
    /// The folder's own files first, then by path.
    pub candidates: Vec<TexCandidate>,
    /// Index into `candidates`. Set, with `translation`, only when exactly one candidate is
    /// English and exactly one is Vietnamese.
    pub original: Option<usize>,
    /// Index into `candidates`.
    pub translation: Option<usize>,
}

/// Lists the main `.tex` files in `folder` and its direct subfolders, and pairs an English
/// one with a Vietnamese one when there is exactly one of each. Names starting with `.` are
/// skipped, as is whatever cannot be read.
pub fn scan_folder(folder: &Path) -> Result<FolderScan, ProjectError> {
    let shown = folder.display().to_string();
    if !folder.is_dir() {
        return Err(ProjectError::NotFound(shown));
    }
    let folder = std::path::absolute(folder)?;

    let (mut files, subfolders) = entries(&folder)?;
    for subfolder in subfolders {
        if let Ok((inner, _)) = entries(&subfolder) {
            files.extend(inner);
        }
    }

    let mut candidates: Vec<TexCandidate> = files
        .iter()
        .filter_map(|file| Some((file, fs::read(file).ok()?)))
        .take(MAX_READ)
        .filter_map(|(file, bytes)| {
            let text = String::from_utf8_lossy(&bytes);
            if !is_root_file(&text) {
                return None;
            }
            let path = file
                .strip_prefix(&folder)
                .ok()?
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/");
            Some(TexCandidate {
                language: language_by_name(&path).or_else(|| language_by_text(&text)),
                has_pdf: file.with_extension("pdf").is_file(),
                path,
            })
        })
        .collect();
    candidates.sort_by_cached_key(|c| (c.path.contains('/'), c.path.to_lowercase()));
    candidates.truncate(MAX_CANDIDATES);

    let (original, translation) = match (
        only(&candidates, TexLanguage::En),
        only(&candidates, TexLanguage::Vi),
    ) {
        (Some(en), Some(vi)) => (Some(en), Some(vi)),
        _ => (None, None),
    };
    Ok(FolderScan {
        name: folder.file_name().map_or_else(
            || folder.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        ),
        folder: folder.display().to_string(),
        candidates,
        original,
        translation,
    })
}

/// The `.tex` files and the subfolders directly in `folder`, each by name.
fn entries(folder: &Path) -> Result<(Vec<PathBuf>, Vec<PathBuf>), ProjectError> {
    let mut files = Vec::new();
    let mut subfolders = Vec::new();
    for entry in fs::read_dir(folder)?.filter_map(Result::ok) {
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            subfolders.push(path);
        } else if path.is_file()
            && path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("tex"))
        {
            files.push(path);
        }
    }
    files.sort();
    subfolders.sort();
    Ok((files, subfolders))
}

/// The language `path` names: by the end of the file's stem (`_en`, `-vi`, `.en`…), else by a
/// folder called `en` or `vi`.
fn language_by_name(path: &str) -> Option<TexLanguage> {
    let named = |name: &str| match name {
        "en" => Some(TexLanguage::En),
        "vi" => Some(TexLanguage::Vi),
        _ => None,
    };
    let path = path.to_lowercase();
    let mut components = path.rsplit('/');
    let file = components.next()?;
    let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
    stem.rsplit_once(['_', '-', '.'])
        .and_then(|(_, suffix)| named(suffix))
        .or_else(|| components.find_map(named))
}

/// Vietnamese with enough of its letters outside comments, English with none of them.
fn language_by_text(text: &str) -> Option<TexLanguage> {
    let letters = uncommented(text)
        .chars()
        .flat_map(char::to_lowercase)
        .filter(|&c| VI_LETTERS.contains(c))
        .take(MIN_VI_LETTERS)
        .count();
    match letters {
        0 => Some(TexLanguage::En),
        MIN_VI_LETTERS => Some(TexLanguage::Vi),
        _ => None,
    }
}

/// The index of the one candidate in `language`, if there is exactly one.
fn only(candidates: &[TexCandidate], language: TexLanguage) -> Option<usize> {
    let mut found = candidates
        .iter()
        .enumerate()
        .filter(|(_, c)| c.language == Some(language));
    let (index, _) = found.next()?;
    found.next().is_none().then_some(index)
}
