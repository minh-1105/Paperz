//! User settings: key-value rows in the `settings` table. Never API keys, which live
//! only in the OS keychain.

use crate::store::Store;

/// The value of `key`, if it is set.
pub async fn get(store: &Store, key: &str) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT value FROM settings WHERE key = ?")
        .bind(key)
        .fetch_optional(store.pool())
        .await
}

/// Unsets `key`; nothing happens if it is not set.
pub async fn remove(store: &Store, key: &str) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM settings WHERE key = ?")
        .bind(key)
        .execute(store.pool())
        .await?;
    Ok(())
}

/// Sets `key`, replacing any earlier value.
pub async fn set(store: &Store, key: &str, value: &str) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO settings (key, value) VALUES (?, ?)
         ON CONFLICT (key) DO UPDATE SET value = excluded.value",
    )
    .bind(key)
    .bind(value)
    .execute(store.pool())
    .await?;
    Ok(())
}
