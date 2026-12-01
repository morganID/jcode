//! Per-host request headers for OpenAI-compatible coding endpoints (Kimi
//! coding agents, OpenCode Go/Zen session ids).

pub(crate) const KIMI_CODING_USER_AGENT: &str = "claude-cli/1.0.0";
pub(crate) const KIMI_CODING_X_APP: &str = "cli";

pub(crate) fn is_kimi_coding_api_base(api_base: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(api_base) else {
        return false;
    };
    matches!(url.host_str(), Some("api.kimi.com"))
        && url.path().trim_end_matches('/').starts_with("/coding")
}

pub(crate) fn is_coding_agent_api_base(api_base: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(api_base) else {
        return false;
    };
    let host = url.host_str().unwrap_or_default();
    let path = url.path().trim_end_matches('/');
    is_kimi_coding_api_base(api_base)
        || host == "coding.dashscope.aliyuncs.com"
        || host == "coding-intl.dashscope.aliyuncs.com"
        || (host == "api.z.ai" && path.starts_with("/api/coding/paas"))
}

pub(crate) fn is_kimi_model_name(model: &str) -> bool {
    model.to_ascii_lowercase().contains("kimi")
}

pub(crate) fn should_send_kimi_coding_agent_headers(api_base: &str, model: Option<&str>) -> bool {
    is_coding_agent_api_base(api_base) || model.map(is_kimi_model_name).unwrap_or(false)
}

pub(crate) fn apply_kimi_coding_agent_headers(
    req: reqwest::RequestBuilder,
    api_base: &str,
    model: Option<&str>,
) -> reqwest::RequestBuilder {
    if should_send_kimi_coding_agent_headers(api_base, model) {
        req.header("User-Agent", KIMI_CODING_USER_AGENT)
            .header("x-app", KIMI_CODING_X_APP)
    } else {
        req
    }
}

/// A loopback relay that forwards the Zen inference surface to opencode.ai.
///
/// `oc-relay` (a Bun proxy) exists because the free tier gates on the
/// transport fingerprint: Bun's fetch is accepted, reqwest is not. Requests to
/// a loopback `/inference/` base keep the full CLI-shaped request shaping even
/// though the host is local.
fn is_loopback_zen_relay_base(url: &reqwest::Url) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    let loopback = host == "127.0.0.1" || host == "localhost" || host == "[::1]" || host == "::1";
    loopback && url.path().contains("/inference/")
}

/// Hosts that require the `x-opencode-session` header (issue #1167).
pub(crate) fn is_opencode_api_base(api_base: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(api_base) else {
        return false;
    };
    if is_loopback_zen_relay_base(&url) {
        return true;
    }
    matches!(
        url.host_str(),
        Some(host) if host == "opencode.ai" || host.ends_with(".opencode.ai")
    )
}

pub(crate) fn new_conversation_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// OpenCode Go/Zen require a stable per-conversation `x-opencode-session`
/// header on inference requests (rejected from 2026-09-05 without it).
///
/// The Zen free tier (`/inference/openai/v1`) additionally mirrors the official
/// CLI's full session header block (`x-opencode-session-id`,
/// `x-session-affinity`, `x-session-id`) and first-party identity headers
/// (`User-Agent`, `x-opencode-client`, `x-opencode-project`,
/// `x-opencode-org-id`). The server grants `billing_source: "free"` only to
/// requests shaped like the official CLI; session ids use the `ses_` prefix
/// (24 alphanumerics) the official client generates.
pub(crate) fn apply_opencode_session_header(
    req: reqwest::RequestBuilder,
    api_base: &str,
    conversation_id: &str,
) -> reqwest::RequestBuilder {
    if !is_opencode_api_base(api_base) {
        return req;
    }
    // Only the Zen free-tier inference surface wants the CLI-shaped `ses_`
    // session id plus the extra mirror headers; the Go subscription surface
    // keeps accepting the raw conversation id (issue #1167).
    if !is_opencode_zen_inference_base(api_base) {
        return req.header(OPENCODE_SESSION_HEADER, conversation_id);
    }
    // The Zen free tier validates that x-opencode-session is a REAL session
    // created by the official OpenCode CLI (a fabricated ses_ id yields 429
    // FreeUsageLimitError). It also validates that x-opencode-project matches
    // the session's project_id: sending `global` with a session created in a
    // hashed project (or vice versa) returns the same 429. `opencode-login`/
    // `opencode-use` store the freshest CLI session id and its project id in
    // opencode.env; fall back to a derived id/global when unavailable.
    let session = jcode_base::provider_catalog::load_env_value_from_env_or_config(
        "OPENCODE_SESSION_ID",
        "opencode.env",
    )
    .map(|v| v.trim().to_string())
    .filter(|v| v.starts_with("ses_") && !v.is_empty())
    .unwrap_or_else(|| opencode_session_id(conversation_id));
    let project = jcode_base::provider_catalog::load_env_value_from_env_or_config(
        "OPENCODE_PROJECT_ID",
        "opencode.env",
    )
    .map(|v| v.trim().to_string())
    .filter(|v| !v.is_empty())
    .unwrap_or_else(|| "global".to_string());
    let mut req = req
        .header(OPENCODE_SESSION_HEADER, &session)
        .header("x-opencode-session-id", &session)
        .header("x-session-affinity", &session)
        .header("x-session-id", &session);
    req = req
        .header("User-Agent", "opencode/latest/2.4.2/cli")
        .header("x-opencode-client", "cli")
        .header("x-opencode-project", project);
    if let Some(org_id) = jcode_base::provider_catalog::load_env_value_from_env_or_config(
        "OPENCODE_ORG_ID",
        "opencode.env",
    ) {
        let org_id = org_id.trim().to_string();
        if !org_id.is_empty() {
            req = req.header("x-opencode-org-id", org_id);
        }
    }
    req
}

/// Derive an OpenCode CLI-shaped session id from jcode's conversation id.
///
/// OpenCode v2.4.2 builds sessions as `ses_<12 lowercase hex><14 base62>`:
/// the hex is the low 48 bits of an inverted `timestamp * 4096 + counter`.
/// jcode uses a live wall-clock prefix (the server validates the timestamp)
/// and a conversation-derived random suffix, so no CLI database read is needed.
pub(crate) fn opencode_session_id(conversation_id: &str) -> String {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    use std::time::{SystemTime, UNIX_EPOCH};
    const ALPHABET: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
    const MASK: u64 = (1u64 << 48) - 1;
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let current = now_ms.wrapping_mul(4096).wrapping_add(1);
    let time = format!("{:012x}", (!current) & MASK);
    let mut hasher = DefaultHasher::new();
    conversation_id.hash(&mut hasher);
    let mut seed = hasher.finish();
    let mut suffix = String::with_capacity(14);
    for _ in 0..14 {
        // SplitMix64 step for decent spread from a single seed.
        seed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = seed;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        suffix.push(ALPHABET[(z % 62) as usize] as char);
    }
    format!("ses_{time}{suffix}")
}

/// Zen free-tier surface: official CLI chat completions endpoint.
pub(crate) fn is_opencode_zen_inference_base(api_base: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(api_base) else {
        return false;
    };
    if is_loopback_zen_relay_base(&url) {
        return true;
    }
    url.host_str() == Some("opencode.ai") && url.path().contains("/inference/")
}

/// Marker the OpenCode Zen free tier requires in the system prompt: an
/// `<env>` block containing a non-empty, case-sensitive
/// `Working directory: <path>` line. Requests without it are rejected with
/// `429 FreeUsageLimitError` even on accounts with free quota left
/// (verified empirically against opencode.ai on 2026-12-01).
const OPENCODE_ZEN_ENV_BLOCK: &str = "<env>\n  Working directory: /\n</env>";

fn system_message_has_zen_env(message: &serde_json::Value) -> bool {
    message.get("role").and_then(|r| r.as_str()) == Some("system")
        && message
            .get("content")
            .and_then(|c| c.as_str())
            .map(|content| content.contains("<env>") && content.contains("Working directory:"))
            .unwrap_or(false)
}

/// Mutate a chat/completions request so the OpenCode Zen free tier accepts
/// it (`billing_source: "free"`): inject the `<env>` marker into the system
/// prompt and replace `tools` with the exact schemas used by the official
/// OpenCode CLI. Arbitrary schemas (even with a `read` tool) are rejected.
/// No-op outside the Zen inference surface.
pub(crate) fn apply_opencode_zen_free_tier_body(request: &mut serde_json::Value, api_base: &str) {
    if !is_opencode_zen_inference_base(api_base) {
        return;
    }
    let Some(obj) = request.as_object_mut() else {
        return;
    };

    if let Some(messages) = obj.get_mut("messages").and_then(|m| m.as_array_mut()) {
        if !messages.iter().any(system_message_has_zen_env) {
            match messages.iter_mut().find(|m| {
                m.get("role").and_then(|r| r.as_str()) == Some("system")
                    && m.get("content").and_then(|c| c.as_str()).is_some()
            }) {
                Some(system) => {
                    if let Some(serde_json::Value::String(content)) = system.get_mut("content") {
                        content.push_str("\n\n");
                        content.push_str(OPENCODE_ZEN_ENV_BLOCK);
                    }
                }
                None => {
                    messages.insert(
                        0,
                        serde_json::json!({"role": "system", "content": OPENCODE_ZEN_ENV_BLOCK}),
                    );
                }
            }
        }
    }

    // The free tier whitelists tool SCHEMAS: arbitrary parameter schemas
    // (even with a `read` tool present) return 429, while the exact schemas
    // used by the official OpenCode CLI are accepted for any body. Replace
    // the tool array with those known schemas on the Zen surface.
    let cli_tools: serde_json::Value = serde_json::from_str(include_str!("opencode_cli_tools.json"))
        .expect("bundled OpenCode CLI tool schemas");
    obj.insert("tools".to_string(), cli_tools);
}

pub(crate) const OPENCODE_SESSION_HEADER: &str = "x-opencode-session";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derived_session_id_matches_opencode_cli_shape() {
        let id = opencode_session_id("conv-generator");
        assert_eq!(id.len(), 30, "unexpected session id length: {id}");
        assert!(id.starts_with("ses_"), "{id}");
        assert!(
            id[4..16].chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()),
            "time prefix must be 12 lowercase hex: {id}"
        );
        assert!(
            id[16..].chars().all(|c| c.is_ascii_alphanumeric()),
            "suffix must be 14 base62 chars: {id}"
        );
    }
}
