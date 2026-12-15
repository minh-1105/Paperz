//! What every command shares.

use paperz_core::library::Library;
use tokio::sync::Mutex;

pub struct AppState {
    pub library: Library,
    /// Held while importing or translating, as in `mcp-server`: imports unpack into a
    /// per-paper directory, and a re-import during a translation could put that translation on
    /// another text.
    #[expect(
        dead_code,
        reason = "taken by the import and translate commands, coming next"
    )]
    pub writing: Mutex<()>,
}

impl AppState {
    pub fn new(library: Library) -> Self {
        Self {
            library,
            writing: Mutex::new(()),
        }
    }
}
