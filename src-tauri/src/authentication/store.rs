//! Refresh token storage. Windows Credential Manager only; never written to disk by us.
use crate::{AppError, AppResult};

#[cfg(windows)]
fn entry() -> AppResult<keyring::Entry> {
    keyring::Entry::new("SPY CLIENT", "microsoft-refresh-token").map_err(|e| AppError::Msg(format!("secure storage: {e}")))
}

#[cfg(windows)]
pub fn save(token: &str) -> AppResult<()> {
    entry()?.set_password(token).map_err(|e| AppError::Msg(format!("secure storage: {e}")))
}
#[cfg(windows)]
pub fn load() -> AppResult<Option<String>> {
    match entry()?.get_password() {
        Ok(t) => Ok(Some(t)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(AppError::Msg(format!("secure storage: {e}"))),
    }
}
#[cfg(windows)]
pub fn clear() -> AppResult<()> {
    match entry()?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(AppError::Msg(format!("secure storage: {e}"))),
    }
}

#[cfg(not(windows))]
pub fn save(_: &str) -> AppResult<()> { Err(AppError::Msg("Secure token storage is only implemented on Windows.".into())) }
#[cfg(not(windows))]
pub fn load() -> AppResult<Option<String>> { Ok(None) }
#[cfg(not(windows))]
pub fn clear() -> AppResult<()> { Ok(()) }
