//! Putting a fake program where a test wants it.

use std::io;
use std::path::Path;

/// `from` under the name `to`. On Unix a link, not a copy: a program still open for writing
/// cannot be started ("text file busy"), and a process another test starts at that moment
/// holds the copy open. Windows has no such rule, but would not delete a link to a program
/// that runs elsewhere.
pub fn place(from: impl AsRef<Path>, to: impl AsRef<Path>) -> io::Result<()> {
    #[cfg(unix)]
    if std::fs::hard_link(&from, &to).is_ok() {
        return Ok(());
    }
    std::fs::copy(from, to).map(drop)
}
