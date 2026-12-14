//! Unpacking arXiv source downloads (`/e-print/<id>`), which are untrusted.
//!
//! A download is one of: a gzipped tar, a plain tar, a single gzipped `.tex` file,
//! or a PDF (no source available). Tar entries are written only when every path
//! component is a plain name; absolute paths, `..`, drive prefixes and `:` are
//! refused. Links and special files are skipped. Total size and file count are
//! capped against archive bombs.

use std::borrow::Cow;
use std::fs;
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};

use flate2::read::GzDecoder;

use super::ArxivError;

/// Limits for unpacking one source archive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnpackLimits {
    /// Maximum total bytes written.
    pub max_bytes: u64,
    /// Maximum number of files written.
    pub max_files: usize,
}

impl Default for UnpackLimits {
    fn default() -> Self {
        Self {
            max_bytes: 512 * 1024 * 1024,
            max_files: 10_000,
        }
    }
}

/// What a source download turned out to be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unpacked {
    /// LaTeX sources; `files` are relative paths with `/` separators.
    Files {
        files: Vec<String>,
        /// Tar entries that were not written (links, special files), for the import report.
        skipped: Vec<String>,
    },
    /// arXiv has only a PDF for this paper; it was saved as `source.pdf`.
    PdfOnly,
}

const GZIP_MAGIC: &[u8] = &[0x1f, 0x8b];
const PDF_MAGIC: &[u8] = b"%PDF";
/// A single gzipped file is saved under this name.
const SINGLE_FILE_NAME: &str = "main.tex";

fn is_tar(bytes: &[u8]) -> bool {
    bytes.get(257..262) == Some(b"ustar")
}

fn io_error(path: &Path) -> impl FnOnce(io::Error) -> ArxivError + '_ {
    move |source| ArxivError::Io {
        path: path.to_owned(),
        source,
    }
}

/// Unpacks `bytes` into `dest`, which must not exist yet or be empty.
pub fn unpack(bytes: &[u8], dest: &Path, limits: UnpackLimits) -> Result<Unpacked, ArxivError> {
    fs::create_dir_all(dest).map_err(io_error(dest))?;
    if let Some(pdf) = pdf_in(bytes, limits.max_bytes)? {
        write_file(&dest.join("source.pdf"), &pdf)?;
        return Ok(Unpacked::PdfOnly);
    }
    if bytes.starts_with(GZIP_MAGIC) {
        let inner = gunzip(bytes, limits.max_bytes)?;
        if is_tar(&inner) {
            return unpack_tar(&inner, dest, limits);
        }
        write_file(&dest.join(SINGLE_FILE_NAME), &inner)?;
        return Ok(Unpacked::Files {
            files: vec![SINGLE_FILE_NAME.to_owned()],
            skipped: Vec::new(),
        });
    }
    if is_tar(bytes) {
        return unpack_tar(bytes, dest, limits);
    }
    Err(ArxivError::UnknownFormat)
}

/// The PDF, if the download is one, possibly gzipped.
pub(super) fn pdf_in(bytes: &[u8], max_bytes: u64) -> Result<Option<Cow<'_, [u8]>>, ArxivError> {
    if bytes.starts_with(PDF_MAGIC) {
        return Ok(Some(Cow::Borrowed(bytes)));
    }
    let mut start = [0; PDF_MAGIC.len()];
    let gzipped = bytes.starts_with(GZIP_MAGIC)
        && GzDecoder::new(bytes).read_exact(&mut start).is_ok()
        && start == PDF_MAGIC;
    gzipped
        .then(|| gunzip(bytes, max_bytes).map(Cow::Owned))
        .transpose()
}

fn gunzip(bytes: &[u8], max_bytes: u64) -> Result<Vec<u8>, ArxivError> {
    let mut out = Vec::new();
    GzDecoder::new(bytes)
        .take(max_bytes.saturating_add(1))
        .read_to_end(&mut out)
        .map_err(|e| ArxivError::Corrupt(e.to_string()))?;
    if out.len() as u64 > max_bytes {
        return Err(ArxivError::TooLarge);
    }
    Ok(out)
}

fn write_file(path: &Path, bytes: &[u8]) -> Result<(), ArxivError> {
    fs::write(path, bytes).map_err(io_error(path))
}

/// The entry path as safe relative components, or `None` if it could escape `dest`.
fn safe_relative(raw: &[u8]) -> Option<(PathBuf, String)> {
    let text = std::str::from_utf8(raw).ok()?;
    if text.is_empty() || text.contains(['\\', ':', '\0']) {
        return None;
    }
    let mut rel = PathBuf::new();
    let mut parts = Vec::new();
    for component in Path::new(text).components() {
        match component {
            Component::Normal(part) => {
                let part = part.to_str()?;
                rel.push(part);
                parts.push(part);
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    if parts.is_empty() {
        return None;
    }
    Some((rel, parts.join("/")))
}

fn unpack_tar(bytes: &[u8], dest: &Path, limits: UnpackLimits) -> Result<Unpacked, ArxivError> {
    let corrupt = |e: io::Error| ArxivError::Corrupt(e.to_string());
    let mut archive = tar::Archive::new(bytes);
    let mut files = Vec::new();
    let mut skipped = Vec::new();
    let mut written: u64 = 0;

    for entry in archive.entries().map_err(corrupt)? {
        let mut entry = entry.map_err(corrupt)?;
        let raw_path = entry.path_bytes().into_owned();
        let shown = String::from_utf8_lossy(&raw_path).into_owned();
        let kind = entry.header().entry_type();

        if kind.is_dir() {
            let (rel, _) = safe_relative(&raw_path).ok_or(ArxivError::UnsafePath(shown))?;
            let dir = dest.join(rel);
            fs::create_dir_all(&dir).map_err(io_error(&dir))?;
            continue;
        }
        if !(kind.is_file() || kind == tar::EntryType::Continuous) {
            // Pax/GNU metadata entries are consumed by the tar crate; anything left
            // here (links, devices, fifos) is never written.
            skipped.push(shown);
            continue;
        }
        let (rel, slash_path) = safe_relative(&raw_path).ok_or(ArxivError::UnsafePath(shown))?;
        if files.len() >= limits.max_files {
            return Err(ArxivError::TooLarge);
        }
        let path = dest.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(io_error(parent))?;
        }
        let remaining = limits.max_bytes.saturating_sub(written);
        let mut file = fs::File::create(&path).map_err(io_error(&path))?;
        let copied = io::copy(
            &mut (&mut entry).take(remaining.saturating_add(1)),
            &mut file,
        )
        .map_err(io_error(&path))?;
        if copied > remaining {
            return Err(ArxivError::TooLarge);
        }
        written += copied;
        files.push(slash_path);
    }
    files.sort();
    files.dedup();
    Ok(Unpacked::Files { files, skipped })
}

/// Picks the main `.tex` file: one with both `\documentclass` and `\begin{document}`
/// outside comments. Preference: `main.tex`, `ms.tex`, `paper.tex`, then the
/// shallowest path, then the largest file.
pub fn find_main_tex(dest: &Path, files: &[String]) -> Option<String> {
    const PREFERRED: [&str; 3] = ["main.tex", "ms.tex", "paper.tex"];
    let mut candidates: Vec<(usize, usize, std::cmp::Reverse<usize>, &String)> = files
        .iter()
        .filter(|f| f.to_ascii_lowercase().ends_with(".tex"))
        .filter_map(|f| {
            let full = f
                .split('/')
                .fold(dest.to_path_buf(), |p, part| p.join(part));
            let bytes = fs::read(full).ok()?;
            let text = String::from_utf8_lossy(&bytes);
            let active: String = text
                .lines()
                .map(|l| l.split('%').next().unwrap_or(""))
                .collect::<Vec<_>>()
                .join("\n");
            if !(active.contains("\\documentclass") && active.contains("\\begin{document}")) {
                return None;
            }
            let name = f.rsplit('/').next().unwrap_or(f).to_ascii_lowercase();
            let rank = PREFERRED
                .iter()
                .position(|p| *p == name)
                .unwrap_or(PREFERRED.len());
            let depth = f.matches('/').count();
            Some((rank, depth, std::cmp::Reverse(bytes.len()), f))
        })
        .collect();
    candidates.sort();
    candidates.first().map(|c| c.3.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_relative_rejects_escapes() {
        for bad in [
            &b"../x"[..],
            b"/etc/passwd",
            b"a/../../x",
            b"C:/x",
            b"C:x",
            b"a\\..\\x",
            b"file.tex:stream",
            b"",
            b".",
            b"./",
        ] {
            assert!(
                safe_relative(bad).is_none(),
                "{:?}",
                String::from_utf8_lossy(bad)
            );
        }
        let (_, slash) = safe_relative(b"./sec/intro.tex").unwrap_or_else(|| panic!("ok"));
        assert_eq!(slash, "sec/intro.tex");
    }
}
