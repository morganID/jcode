//! Native Cline device login (WorkOS device code + Cline account registration).
//!
//! Cline's SDK signs in through WorkOS, then registers the resulting token pair
//! with Cline's own API. The account token returned by `/auth/register` is what
//! the OpenAI-compatible Cline endpoint expects as `Bearer workos:<token>`.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::Duration;

pub const PROFILE_ID: &str = "cline";
pub const API_KEY_ENV: &str = "CLINE_API_KEY";
pub const ENV_FILE: &str = "cline.env";
const BASE_URL: &str = "https://api.cline.bot/api/v1";
const DEVICE_URL: &str = "https://api.workos.com/user_management/authorize/device";
const TOKEN_URL: &str = "https://api.workos.com/user_management/authenticate";
const CLIENT_ID: &str = "client_01K3A541FN8TA3EPPHTD2325AR"; // gitleaks:allow
const CREDENTIALS_FILE: &str = "cline_oauth.json";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Account {
    pub label: String,
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub user_id: Option<String>,
    #[serde(default)]
    pub expires_at_ms: Option<i64>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct AuthFile {
    #[serde(default)]
    active_label: Option<String>,
    #[serde(default)]
    accounts: Vec<Account>,
}

#[derive(Debug, Clone)]
pub struct DeviceChallenge {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub interval: u64,
    pub expires_in: i64,
}

#[derive(Debug, Clone)]
pub struct Credentials {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub email: Option<String>,
    pub user_id: Option<String>,
    pub expires_at_ms: Option<i64>,
}

#[derive(Debug, Clone)]
pub enum PollOutcome {
    Pending,
    SlowDown { interval: u64 },
    Denied,
    Expired,
    Ready(Credentials),
}

#[derive(Deserialize)]
struct DeviceReply {
    device_code: String,
    user_code: String,
    verification_uri: String,
    #[serde(default)]
    interval: Option<u64>,
    #[serde(default)]
    expires_in: Option<i64>,
}

#[derive(Deserialize)]
struct TokenReply {
    #[serde(default)]
    access_token: Option<String>,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default)]
    error: Option<String>,
}

pub fn http_client() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .user_agent(jcode_provider_core::JCODE_USER_AGENT)
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(REQUEST_TIMEOUT)
        .build()?)
}

fn form(pairs: &[(&str, &str)]) -> String {
    fn encode(value: &str) -> String {
        let mut out = String::with_capacity(value.len());
        for byte in value.bytes() {
            match byte {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                    out.push(byte as char)
                }
                other => out.push_str(&format!("%{other:02X}")),
            }
        }
        out
    }
    pairs
        .iter()
        .map(|(key, value)| format!("{key}={}", encode(value)))
        .collect::<Vec<_>>()
        .join("&")
}

pub async fn begin_login(client: &reqwest::Client) -> Result<DeviceChallenge> {
    let response = client
        .post(DEVICE_URL)
        .header(reqwest::header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(form(&[("client_id", CLIENT_ID)]))
        .send()
        .await
        .context("Cline device authorization request failed")?;
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    if !status.is_success() {
        anyhow::bail!("Cline device authorization failed with HTTP {status}");
    }
    let reply: DeviceReply =
        serde_json::from_str(&body).context("Cline device authorization reply was not JSON")?;
    Ok(DeviceChallenge {
        device_code: reply.device_code,
        user_code: reply.user_code,
        verification_uri: reply.verification_uri,
        interval: reply.interval.unwrap_or(5).max(1),
        expires_in: reply.expires_in.unwrap_or(1800).max(60),
    })
}

pub async fn poll_login(
    client: &reqwest::Client,
    challenge: &DeviceChallenge,
) -> Result<PollOutcome> {
    let response = client
        .post(TOKEN_URL)
        .header(reqwest::header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(form(&[
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
            ("device_code", &challenge.device_code),
            ("client_id", CLIENT_ID),
        ]))
        .send()
        .await
        .context("Cline device token request failed")?;
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    let reply: TokenReply = match serde_json::from_str(&body) {
        Ok(reply) => reply,
        Err(_) => anyhow::bail!("Cline device token reply was not JSON (HTTP {status})"),
    };
    let Some(access) = reply.access_token.filter(|token| !token.is_empty()) else {
        return Ok(match reply.error.as_deref() {
            Some("authorization_pending") => PollOutcome::Pending,
            Some("slow_down") => PollOutcome::SlowDown {
                interval: challenge.interval.saturating_add(1),
            },
            Some("access_denied" | "invalid_grant") => PollOutcome::Denied,
            Some("expired_token") => PollOutcome::Expired,
            _ => anyhow::bail!("Cline device token failed with HTTP {status}"),
        });
    };
    let Some(refresh) = reply.refresh_token.filter(|token| !token.is_empty()) else {
        anyhow::bail!("Cline login returned no refresh token");
    };

    let response = client
        .post(format!("{BASE_URL}/auth/register"))
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .json(&serde_json::json!({
            "accessToken": access,
            "refreshToken": refresh,
        }))
        .send()
        .await
        .context("Cline account registration failed")?;
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    if !status.is_success() {
        anyhow::bail!("Cline account registration failed with HTTP {status}");
    }
    let value: serde_json::Value =
        serde_json::from_str(&body).context("Cline registration reply was not JSON")?;
    if value.get("success").and_then(serde_json::Value::as_bool) == Some(false) {
        anyhow::bail!("Cline account registration was refused");
    }
    let data = value.get("data").unwrap_or(&value);
    let access = data
        .get("accessToken")
        .and_then(serde_json::Value::as_str)
        .filter(|token| !token.is_empty())
        .context("Cline registration returned no accessToken")?
        .to_string();
    let refresh = data
        .get("refreshToken")
        .and_then(serde_json::Value::as_str)
        .filter(|token| !token.is_empty())
        .map(str::to_string);
    let info = data.get("userInfo").unwrap_or(data);
    Ok(PollOutcome::Ready(Credentials {
        access_token: access.clone(),
        refresh_token: refresh,
        email: info
            .get("email")
            .and_then(serde_json::Value::as_str)
            .map(str::to_string),
        user_id: info
            .get("clineUserId")
            .and_then(serde_json::Value::as_str)
            .map(str::to_string),
        expires_at_ms: expiry_from_value(data, &access),
    }))
}

fn jwt_expiry_ms(token: &str) -> Option<i64> {
    use base64::Engine as _;
    let token = token.strip_prefix("workos:").unwrap_or(token);
    let payload = token.split('.').nth(1)?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload)
        .ok()?;
    let value: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    value.get("exp")?.as_i64()?.checked_mul(1_000)
}

fn expiry_from_value(data: &serde_json::Value, access: &str) -> Option<i64> {
    data.get("expiresAt")
        .and_then(serde_json::Value::as_str)
        .and_then(|value| chrono::DateTime::parse_from_rfc3339(value).ok())
        .map(|value| value.timestamp_millis())
        .or_else(|| jwt_expiry_ms(access))
}

pub async fn refresh_account(
    client: &reqwest::Client,
    account: &Account,
) -> Result<Credentials> {
    let refresh_token = account
        .refresh_token
        .as_deref()
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .context("Cline account has no refresh token")?;
    let response = client
        .post(format!("{BASE_URL}/auth/refresh"))
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .json(&serde_json::json!({
            "refreshToken": refresh_token,
            "grantType": "refresh_token",
        }))
        .send()
        .await
        .context("Cline token refresh failed")?;
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    if !status.is_success() {
        anyhow::bail!("Cline token refresh failed with HTTP {status}");
    }
    let value: serde_json::Value =
        serde_json::from_str(&body).context("Cline refresh reply was not JSON")?;
    if value.get("success").and_then(serde_json::Value::as_bool) == Some(false) {
        anyhow::bail!("Cline token refresh was refused");
    }
    let data = value.get("data").unwrap_or(&value);
    let access = data
        .get("accessToken")
        .and_then(serde_json::Value::as_str)
        .filter(|token| !token.is_empty())
        .context("Cline refresh returned no accessToken")?
        .to_string();
    let refresh = data
        .get("refreshToken")
        .and_then(serde_json::Value::as_str)
        .filter(|token| !token.is_empty())
        .map(str::to_string)
        .or_else(|| account.refresh_token.clone());
    let info = data.get("userInfo").unwrap_or(data);
    Ok(Credentials {
        access_token: access.clone(),
        refresh_token: refresh,
        email: info
            .get("email")
            .and_then(serde_json::Value::as_str)
            .map(str::to_string)
            .or_else(|| account.email.clone()),
        user_id: info
            .get("clineUserId")
            .and_then(serde_json::Value::as_str)
            .map(str::to_string)
            .or_else(|| account.user_id.clone()),
        expires_at_ms: expiry_from_value(data, &access),
    })
}

fn path() -> Result<PathBuf> {
    Ok(crate::storage::jcode_dir()?.join(CREDENTIALS_FILE))
}

fn load() -> Result<AuthFile> {
    let path = path()?;
    if !path.exists() {
        return Ok(AuthFile::default());
    }
    let text = std::fs::read_to_string(&path)?;
    Ok(serde_json::from_str(&text).unwrap_or_default())
}

fn save(file: &AuthFile) -> Result<()> {
    let path = path()?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, serde_json::to_string_pretty(file)?)?;
    Ok(())
}

pub fn save_account(requested_label: Option<&str>, credentials: Credentials) -> Result<String> {
    let mut file = load()?;
    let label = match requested_label.map(str::trim).filter(|label| !label.is_empty()) {
        Some(label) => label.to_string(),
        None => crate::auth::account_store::next_account_label(
            PROFILE_ID,
            file.accounts.iter().map(|account| account.label.as_str()),
        ),
    };
    let access_token = credentials.access_token;
    let account = Account {
        label: label.clone(),
        access_token: access_token.clone(),
        refresh_token: credentials.refresh_token,
        email: credentials.email,
        user_id: credentials.user_id,
        expires_at_ms: credentials.expires_at_ms,
    };
    if let Some(existing) = file.accounts.iter_mut().find(|item| item.label == label) {
        *existing = account;
    } else {
        file.accounts.push(account);
    }
    file.active_label = Some(label.clone());
    save(&file)?;
    // The TUI model switch validates the compatible profile through the
    // generic API-key slot. Keep that slot in sync with the device-OAuth
    // account so switching models does not report "CLINE_API_KEY not found".
    // Cline's API requires the `workos:` scheme on account tokens; the
    // generic compatible runtime sends this value verbatim as a Bearer token.
    let env_token = if access_token.starts_with("workos:") {
        access_token
    } else {
        format!("workos:{access_token}")
    };
    let _ = crate::provider_catalog::save_env_value_to_env_file(
        API_KEY_ENV,
        ENV_FILE,
        Some(&env_token),
    );
    Ok(label)
}

pub fn active_account() -> Result<Account> {
    let file = load()?;
    let label = file
        .active_label
        .or_else(|| file.accounts.first().map(|account| account.label.clone()))
        .context("No Cline account is configured. Run `jcode login cline`.")?;
    file.accounts
        .into_iter()
        .find(|account| account.label == label)
        .context("The active Cline account is missing. Run `jcode login cline` again.")
}

pub fn accounts() -> Result<Vec<Account>> {
    Ok(load()?.accounts)
}

/// Refresh the active Cline account when its access token is close to expiry.
pub async fn ensure_fresh_account() -> Result<Account> {
    let account = active_account()?;
    let now = chrono::Utc::now().timestamp_millis();
    if account
        .expires_at_ms
        .is_some_and(|expires_at| expires_at > now + 5 * 60 * 1_000)
    {
        return Ok(account);
    }
    if account.refresh_token.is_none() {
        return Ok(account);
    }
    let client = http_client()?;
    let credentials = refresh_account(&client, &account).await?;
    save_account(Some(&account.label), credentials)?;
    active_account()
}

/// Remove every saved Cline device-OAuth account and clear the API-key slot
/// used by the generic compatible runtime.
pub fn clear_accounts() -> Result<usize> {
    let file = load().unwrap_or_default();
    let removed = file.accounts.len();
    let path = path()?;
    if path.exists() {
        std::fs::remove_file(&path)
            .with_context(|| format!("failed to remove {}", path.display()))?;
    }
    let _ = crate::provider_catalog::save_env_value_to_env_file(API_KEY_ENV, ENV_FILE, None);
    Ok(removed)
}
