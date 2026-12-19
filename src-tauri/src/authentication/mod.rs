//! Microsoft -> Xbox Live -> XSTS -> Minecraft services, via the official OAuth device-code flow.
//! No password is ever seen by SPY CLIENT. The refresh token lives in Windows Credential Manager.
pub mod store;

use crate::{settings, AppError, AppResult};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const DEVICE_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode";
const TOKEN_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";
const XBL_URL: &str = "https://user.auth.xboxlive.com/user/authenticate";
const XSTS_URL: &str = "https://xsts.auth.xboxlive.com/xsts/authorize";
const MC_LOGIN_URL: &str = "https://api.minecraftservices.com/authentication/login_with_xbox";
const MC_PROFILE_URL: &str = "https://api.minecraftservices.com/minecraft/profile";
const SCOPE: &str = "XboxLive.signin offline_access";

static CANCEL: AtomicBool = AtomicBool::new(false);
static SESSION: Mutex<Option<Session>> = Mutex::new(None);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Account {
    pub name: String,
    pub uuid: String,
}

#[derive(Debug, Clone)]
pub struct Session {
    pub name: String,
    pub uuid: String,
    pub access_token: String,
    pub expires_at: Instant,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceCode {
    pub user_code: String,
    pub verification_uri: String,
    pub device_code: String,
    pub interval: u64,
    pub expires_in: u64,
}

fn http() -> AppResult<reqwest::Client> {
    Ok(reqwest::Client::builder().connect_timeout(Duration::from_secs(15)).timeout(Duration::from_secs(30)).user_agent("SPY-CLIENT/0.1").build()?)
}

fn client_id() -> AppResult<String> {
    let id = settings::load()?.ms_client_id;
    if id.is_empty() {
        return Err(AppError::Msg("Enter your Azure application (client) ID in Settings > Account first.".into()));
    }
    Ok(id)
}

pub fn xsts_error_message(code: u64) -> String {
    match code {
        2148916233 => "This Microsoft account has no Xbox profile. Sign in once at minecraft.net to create one.".into(),
        2148916235 => "Xbox Live is not available in your country/region.".into(),
        2148916236 | 2148916237 => "This account needs adult verification on Xbox.".into(),
        2148916238 => "This is a child account. A parent must add it to a Microsoft family group and allow online play.".into(),
        c => format!("Xbox authentication was refused (XErr {c})."),
    }
}

pub fn identity_token(uhs: &str, xsts: &str) -> String {
    format!("XBL3.0 x={uhs};{xsts}")
}

fn token_and_uhs(v: &Value) -> AppResult<(String, String)> {
    let t = v["Token"].as_str().ok_or_else(|| AppError::Msg("Xbox response had no token".into()))?;
    let u = v["DisplayClaims"]["xui"][0]["uhs"].as_str().ok_or_else(|| AppError::Msg("Xbox response had no user hash".into()))?;
    Ok((t.to_string(), u.to_string()))
}

pub async fn device_start() -> AppResult<DeviceCode> {
    let id = client_id()?;
    let v: Value = http()?.post(DEVICE_URL).form(&[("client_id", id.as_str()), ("scope", SCOPE)]).send().await?.json().await?;
    if let Some(e) = v["error"].as_str() {
        return Err(AppError::Msg(format!("Microsoft rejected the client ID: {e} {}", v["error_description"].as_str().unwrap_or(""))));
    }
    Ok(DeviceCode {
        user_code: v["user_code"].as_str().unwrap_or("").into(),
        verification_uri: v["verification_uri"].as_str().unwrap_or("https://www.microsoft.com/link").into(),
        device_code: v["device_code"].as_str().unwrap_or("").into(),
        interval: v["interval"].as_u64().unwrap_or(5),
        expires_in: v["expires_in"].as_u64().unwrap_or(900),
    })
}

async fn xbox_to_minecraft(c: &reqwest::Client, ms_access: &str) -> AppResult<Session> {
    let xbl: Value = c.post(XBL_URL).json(&json!({
        "Properties": {"AuthMethod": "RPS", "SiteName": "user.auth.xboxlive.com", "RpsTicket": format!("d={ms_access}")},
        "RelyingParty": "http://auth.xboxlive.com", "TokenType": "JWT"
    })).send().await?.json().await?;
    let (xbl_token, uhs) = token_and_uhs(&xbl)?;

    let r = c.post(XSTS_URL).json(&json!({
        "Properties": {"SandboxId": "RETAIL", "UserTokens": [xbl_token]},
        "RelyingParty": "rp://api.minecraftservices.com/", "TokenType": "JWT"
    })).send().await?;
    let status = r.status();
    let xsts: Value = r.json().await?;
    if !status.is_success() {
        return Err(AppError::Msg(xsts_error_message(xsts["XErr"].as_u64().unwrap_or(0))));
    }
    let (xsts_token, _) = token_and_uhs(&xsts)?;

    let r = c.post(MC_LOGIN_URL).json(&json!({"identityToken": identity_token(&uhs, &xsts_token)})).send().await?;
    let status = r.status();
    let mc: Value = r.json().await?;
    if status.as_u16() == 403 {
        return Err(AppError::Msg("Mojang refused this app registration. A new Azure app must be approved by Mojang before it can sign in to Minecraft (see Settings > Account).".into()));
    }
    let mc_token = mc["access_token"].as_str().ok_or_else(|| AppError::Msg(format!("Minecraft login failed ({status}).")))?.to_string();
    let expires = mc["expires_in"].as_u64().unwrap_or(86400);

    let r = c.get(MC_PROFILE_URL).bearer_auth(&mc_token).send().await?;
    if r.status().as_u16() == 404 {
        return Err(AppError::Msg("This Microsoft account does not own Minecraft: Java Edition.".into()));
    }
    let p: Value = r.error_for_status()?.json().await?;
    Ok(Session {
        name: p["name"].as_str().unwrap_or("").into(),
        uuid: p["id"].as_str().unwrap_or("").into(),
        access_token: mc_token,
        expires_at: Instant::now() + Duration::from_secs(expires),
    })
}

fn save_account(a: Option<&Account>) -> AppResult<()> {
    let c = settings::open_db_at(&settings::db_path()?)?;
    match a {
        Some(a) => { c.execute("INSERT INTO kv(key,value) VALUES('account',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![serde_json::to_string(a)?])?; }
        None => { c.execute("DELETE FROM kv WHERE key='account'", [])?; }
    }
    Ok(())
}

pub fn load_account() -> AppResult<Option<Account>> {
    let c = settings::open_db_at(&settings::db_path()?)?;
    let v: Option<String> = c.query_row("SELECT value FROM kv WHERE key='account'", [], |r| r.get(0)).ok();
    Ok(v.and_then(|j| serde_json::from_str(&j).ok()))
}

pub async fn device_finish(device_code: &str, interval: u64, expires_in: u64) -> AppResult<Account> {
    let id = client_id()?;
    let c = http()?;
    CANCEL.store(false, Ordering::SeqCst);
    let deadline = Instant::now() + Duration::from_secs(expires_in);
    let mut wait = interval.max(5);
    loop {
        for _ in 0..wait {
            if CANCEL.load(Ordering::SeqCst) { return Err(AppError::Msg("Sign-in cancelled.".into())); }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        if Instant::now() > deadline { return Err(AppError::Msg("The sign-in code expired. Start again.".into())); }
        let v: Value = c.post(TOKEN_URL).form(&[
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"), ("client_id", id.as_str()), ("device_code", device_code),
        ]).send().await?.json().await?;
        if let Some(at) = v["access_token"].as_str() {
            let session = xbox_to_minecraft(&c, at).await?;
            if let Some(rt) = v["refresh_token"].as_str() { store::save(rt)?; }
            let acc = Account { name: session.name.clone(), uuid: session.uuid.clone() };
            save_account(Some(&acc))?;
            *SESSION.lock().unwrap() = Some(session);
            return Ok(acc);
        }
        match v["error"].as_str() {
            Some("authorization_pending") => {}
            Some("slow_down") => wait += 5,
            Some("authorization_declined") => return Err(AppError::Msg("Sign-in was declined.".into())),
            Some("expired_token") => return Err(AppError::Msg("The sign-in code expired. Start again.".into())),
            Some(e) => return Err(AppError::Msg(format!("Microsoft sign-in failed: {e} {}", v["error_description"].as_str().unwrap_or("")))),
            None => return Err(AppError::Msg("Unexpected response from Microsoft.".into())),
        }
    }
}

/// A valid Minecraft session, refreshing silently when needed. `None` = not signed in (offline mode).
/// A signed-in user whose refresh fails gets an error, never a silent downgrade to offline.
pub async fn ensure_session() -> AppResult<Option<Session>> {
    if let Some(s) = SESSION.lock().unwrap().clone() {
        if s.expires_at > Instant::now() + Duration::from_secs(300) { return Ok(Some(s)); }
    }
    let Some(acc) = load_account()? else { return Ok(None) };
    let id = client_id()?;
    let rt = store::load()?.ok_or_else(|| AppError::Msg("Saved sign-in is missing. Sign in again in Settings > Account.".into()))?;
    let c = http()?;
    let v: Value = c.post(TOKEN_URL).form(&[("grant_type", "refresh_token"), ("client_id", id.as_str()), ("refresh_token", rt.as_str()), ("scope", SCOPE)]).send().await?.json().await?;
    let at = v["access_token"].as_str().ok_or_else(|| AppError::Msg("Your Microsoft session expired. Sign in again in Settings > Account.".into()))?;
    let session = xbox_to_minecraft(&c, at).await?;
    if session.uuid != acc.uuid { return Err(AppError::Msg("Signed-in account changed. Sign in again.".into())); }
    if let Some(new_rt) = v["refresh_token"].as_str() { store::save(new_rt)?; }
    *SESSION.lock().unwrap() = Some(session.clone());
    Ok(Some(session))
}

pub fn logout() -> AppResult<()> {
    *SESSION.lock().unwrap() = None;
    store::clear()?;
    save_account(None)
}

pub mod commands {
    use super::*;

    #[tauri::command]
    pub async fn ms_login_start() -> AppResult<DeviceCode> { device_start().await }
    #[tauri::command]
    pub async fn ms_login_finish(device_code: String, interval: u64, expires_in: u64) -> AppResult<Account> { device_finish(&device_code, interval, expires_in).await }
    #[tauri::command]
    pub fn ms_login_cancel() { CANCEL.store(true, Ordering::SeqCst); }
    #[tauri::command]
    pub fn get_account() -> AppResult<Option<Account>> { load_account() }
    #[tauri::command]
    pub fn ms_logout() -> AppResult<()> { logout() }

    /// Only the Microsoft/Mojang pages the sign-in flow needs may be opened.
    #[tauri::command]
    pub fn open_url(url: String) -> AppResult<()> {
        let host = url.strip_prefix("https://").and_then(|r| r.split('/').next()).unwrap_or("");
        if !["www.microsoft.com", "microsoft.com", "login.live.com", "login.microsoftonline.com", "aka.ms", "portal.azure.com", "learn.microsoft.com", "www.minecraft.net"].contains(&host) {
            return Err(AppError::Msg("That address is not allowed.".into()));
        }
        crate::filesystem::open_target(&url)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn xsts_errors_are_explained() {
        assert!(xsts_error_message(2148916233).contains("no Xbox profile"));
        assert!(xsts_error_message(2148916238).contains("child"));
        assert!(xsts_error_message(1).contains("XErr 1"));
    }
    #[test]
    fn identity_token_format() {
        assert_eq!(identity_token("123", "tok"), "XBL3.0 x=123;tok");
    }
    #[test]
    fn parses_xbox_response() {
        let v = json!({"Token":"abc","DisplayClaims":{"xui":[{"uhs":"999"}]}});
        assert_eq!(token_and_uhs(&v).unwrap(), ("abc".into(), "999".into()));
        assert!(token_and_uhs(&json!({})).is_err());
    }
    #[test]
    fn client_id_validation_in_settings() {
        let mut s = settings::Settings::default();
        s.ms_client_id = "  12345678-1234-1234-1234-1234567890AB ".into();
        assert_eq!(s.clone().sanitized().ms_client_id, "12345678-1234-1234-1234-1234567890ab");
        s.ms_client_id = "not-a-guid".into();
        assert_eq!(s.sanitized().ms_client_id, "");
    }
}
