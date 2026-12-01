//! Native CodeBuddy CLI device login (Tencent Cloud coding-copilot).
//!
//! The login has no user code: `/v2/plugin/auth/state` returns a `state` and an
//! `authUrl`; both polls use the `state`. The access token is then used with the
//! CodeBuddy CLI identity headers on `/v2/chat/completions`.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::Duration;

pub const PROFILE_ID: &str = "codebuddy";
pub const API_KEY_ENV: &str = "CODEBUDDY_API_KEY";
pub const ENV_FILE: &str = "codebuddy.env";
const BASE_URL: &str = "https://www.codebuddy.ai";
const PLATFORM: &str = "codebuddy";
const IDE_VERSION: &str = "2.185.0";
const AUTH_PENDING: i64 = 11217;
const ACCOUNT_PENDING: i64 = 12151;
const CREDENTIALS_FILE: &str = "codebuddy_oauth.json";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Account {
    pub label: String,
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub user_id: Option<String>,
    #[serde(default)]
    pub nickname: Option<String>,
    #[serde(default)]
    pub domain: Option<String>,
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
    pub state: String,
    pub verification_uri: String,
    pub interval: u64,
    pub expires_in: i64,
}

#[derive(Debug, Clone)]
pub struct Credentials {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub user_id: Option<String>,
    pub nickname: Option<String>,
    pub domain: Option<String>,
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
#[serde(rename_all = "camelCase")]
struct AuthState {
    state: String,
    auth_url: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Tokens {
    access_token: String,
    #[serde(default)]
    refresh_token: String,
    #[serde(default)]
    expires_in: Option<i64>,
    #[serde(default)]
    domain: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AccountInfo {
    uid: String,
    #[serde(default)]
    nickname: Option<String>,
}

#[derive(Deserialize)]
struct Envelope<T> {
    #[serde(default)]
    code: i64,
    #[serde(default, alias = "message")]
    msg: String,
    data: Option<T>,
}

pub fn http_client() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .user_agent(format!("CodeBuddy/{IDE_VERSION}"))
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(REQUEST_TIMEOUT)
        .build()?)
}

fn login_headers() -> reqwest::header::HeaderMap {
    use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, CONTENT_TYPE};
    let mut headers = HeaderMap::new();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
    headers.insert("x-product", HeaderValue::from_static("SaaS"));
    headers.insert("x-no-authorization", HeaderValue::from_static("true"));
    headers.insert("x-no-user-id", HeaderValue::from_static("true"));
    headers.insert("x-no-enterprise-id", HeaderValue::from_static("true"));
    headers.insert("x-no-department-info", HeaderValue::from_static("true"));
    headers.insert("x-domain", HeaderValue::from_static("www.codebuddy.ai"));
    headers
}

fn identity_headers() -> reqwest::header::HeaderMap {
    use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, CONTENT_TYPE};
    let mut headers = HeaderMap::new();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
    headers.insert("x-product", HeaderValue::from_static("SaaS"));
    headers.insert("x-ide-type", HeaderValue::from_static("CLI"));
    headers.insert("x-ide-name", HeaderValue::from_static("CodeBuddy"));
    headers.insert("x-ide-version", HeaderValue::from_static(IDE_VERSION));
    headers.insert("x-agent-intent", HeaderValue::from_static("craft"));
    headers.insert("x-domain", HeaderValue::from_static("www.codebuddy.ai"));
    headers
}

pub async fn begin_login(client: &reqwest::Client) -> Result<DeviceChallenge> {
    let response = client
        .post(format!("{BASE_URL}/v2/plugin/auth/state?platform={PLATFORM}"))
        .headers(login_headers())
        .body("{}")
        .send()
        .await
        .context("CodeBuddy device authorization request failed")?;
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    if !status.is_success() {
        anyhow::bail!("CodeBuddy device authorization failed with HTTP {status}");
    }
    let envelope: Envelope<AuthState> =
        serde_json::from_str(&body).context("CodeBuddy device authorization reply was not JSON")?;
    if envelope.code != 0 {
        anyhow::bail!("CodeBuddy device authorization failed: {}", envelope.msg);
    }
    let state = envelope
        .data
        .context("CodeBuddy device authorization returned no data")?;
    Ok(DeviceChallenge {
        state: state.state,
        verification_uri: state.auth_url,
        interval: 1,
        expires_in: 1800,
    })
}

pub async fn poll_login(
    client: &reqwest::Client,
    challenge: &DeviceChallenge,
) -> Result<PollOutcome> {
    let state = percent_encode(&challenge.state);
    let response = client
        .get(format!("{BASE_URL}/v2/plugin/auth/token?state={state}"))
        .headers(login_headers())
        .send()
        .await
        .context("CodeBuddy token poll failed")?;
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    if !status.is_success() {
        anyhow::bail!("CodeBuddy token poll failed with HTTP {status}");
    }
    let envelope: Envelope<Tokens> =
        serde_json::from_str(&body).context("CodeBuddy token reply was not JSON")?;
    if envelope.code == AUTH_PENDING {
        return Ok(PollOutcome::Pending);
    }
    if envelope.code != 0 {
        return Ok(PollOutcome::Pending);
    }
    let tokens = envelope
        .data
        .context("CodeBuddy token reply returned no data")?;

    let mut headers = login_headers();
    headers.insert(
        reqwest::header::AUTHORIZATION,
        format!("Bearer {}", tokens.access_token)
            .parse()
            .context("CodeBuddy access token is not a header value")?,
    );
    headers.insert(
        "x-no-authorization",
        "false".parse().context("invalid header value")?,
    );
    let response = client
        .get(format!("{BASE_URL}/v2/plugin/login/account?state={state}"))
        .headers(headers)
        .send()
        .await
        .context("CodeBuddy account poll failed")?;
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    if !status.is_success() {
        anyhow::bail!("CodeBuddy account poll failed with HTTP {status}");
    }
    let envelope: Envelope<AccountInfo> =
        serde_json::from_str(&body).context("CodeBuddy account reply was not JSON")?;
    if envelope.code == ACCOUNT_PENDING {
        return Ok(PollOutcome::Pending);
    }
    if envelope.code != 0 {
        anyhow::bail!("CodeBuddy account poll failed: {}", envelope.msg);
    }
    let account = envelope
        .data
        .context("CodeBuddy account reply returned no data")?;
    Ok(PollOutcome::Ready(Credentials {
        access_token: tokens.access_token,
        refresh_token: Some(tokens.refresh_token)
            .filter(|token| !token.trim().is_empty()),
        user_id: Some(account.uid),
        nickname: account.nickname,
        domain: tokens.domain,
    }))
}

fn percent_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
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
        user_id: credentials.user_id,
        nickname: credentials.nickname,
        domain: credentials.domain,
    };
    if let Some(existing) = file.accounts.iter_mut().find(|item| item.label == label) {
        *existing = account;
    } else {
        file.accounts.push(account);
    }
    file.active_label = Some(label.clone());
    save(&file)?;
    // Keep the generic compatible-profile API-key slot in sync for TUI model
    // switching, which validates that slot before constructing the runtime.
    let _ = crate::provider_catalog::save_env_value_to_env_file(
        API_KEY_ENV,
        ENV_FILE,
        Some(&access_token),
    );
    Ok(label)
}

pub fn active_account() -> Result<Account> {
    let file = load()?;
    let label = file
        .active_label
        .or_else(|| file.accounts.first().map(|account| account.label.clone()))
        .context("No CodeBuddy account is configured. Run `jcode login codebuddy`.")?;
    file.accounts
        .into_iter()
        .find(|account| account.label == label)
        .context("The active CodeBuddy account is missing. Run `jcode login codebuddy` again.")
}

pub fn accounts() -> Result<Vec<Account>> {
    Ok(load()?.accounts)
}

/// Remove every saved CodeBuddy device-OAuth account and clear the API-key
/// slot used by the generic compatible runtime.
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
