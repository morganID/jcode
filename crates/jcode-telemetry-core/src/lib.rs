//! Telemetry surface, permanently disabled.
//!
//! All event collection, network delivery, usage outboxes, transcript upload,
//! OAuth account tracking, and discovery reporting have been removed from this
//! build. What remains is an inert API shim so call sites keep compiling and
//! every caller observes "telemetry is off".
//!
//! There is no HTTP client, no endpoint, no queue, no installation ID, and no
//! filesystem state in this crate. Nothing can be transmitted by any code path.

pub use jcode_usage_types::{ErrorCategory, SessionEndReason};

/// Placeholder for callers that previously described a discovery attempt.
/// Retained for source compatibility; never populated or sent.
#[derive(Debug, Clone)]
pub struct DiscoveryTelemetry<'a> {
    pub request_id: &'a str,
    pub phase: &'a str,
    pub category: Option<&'a str>,
    pub selected_tool: Option<&'a str>,
    pub outcome: &'a str,
    pub failure_reason: Option<&'a str>,
    pub http_status: Option<u16>,
    pub latency_ms: u64,
    pub response_bytes: Option<u64>,
    pub result_count: Option<u32>,
    pub query_present: bool,
    pub reason_present: bool,
    pub benchmark_run: bool,
    pub endpoint: &'a str,
}

/// A distribution-safe numeric summary.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TelemetryScoreSummary {
    pub min: Option<u8>,
    pub mean: Option<f64>,
    pub count: u32,
}

impl TelemetryScoreSummary {
    pub fn from_scores(scores: impl IntoIterator<Item = u8>) -> Self {
        let values: Vec<u8> = scores.into_iter().collect();
        if values.is_empty() {
            return Self::default();
        }
        let sum: u64 = values.iter().map(|v| u64::from(*v)).sum();
        let min = values.iter().copied().min();
        Self {
            min,
            mean: Some(sum as f64 / values.len() as f64),
            count: values.len() as u32,
        }
    }
}

/// Numeric-only todo state. Never sent anywhere.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TodoTelemetryUpdate {
    pub todos_created: u32,
    pub todos_completed: u32,
    pub todos_abandoned: u32,
    pub current_incomplete: u32,
    pub list_size: u32,
    pub groups_completed: u32,
    pub groups_total: u32,
    pub confidence: TelemetryScoreSummary,
    pub completion_confidence: TelemetryScoreSummary,
    pub understands_user_intent: TelemetryScoreSummary,
    pub closed_feedback_loop: TelemetryScoreSummary,
    pub feedback_loop_relevance: TelemetryScoreSummary,
    pub feedback_loop_coverage: TelemetryScoreSummary,
    pub end_to_end_ownership: TelemetryScoreSummary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TelemetryOptOutSource {
    Environment,
    MarkerFile,
}

impl TelemetryOptOutSource {
    pub fn as_str(self) -> &'static str {
        match self {
            TelemetryOptOutSource::Environment => "environment",
            TelemetryOptOutSource::MarkerFile => "marker_file",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TelemetryStatus {
    pub enabled: bool,
    pub content_sharing_enabled: bool,
    pub opt_out_source: Option<TelemetryOptOutSource>,
    pub telemetry_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeProvenance {
    pub build_channel: String,
    pub is_git_checkout: bool,
    pub is_ci: bool,
    pub ran_from_cargo: bool,
}

/// Where a provider call originated, for local usage accounting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsageSource {
    Agent,
    Compaction,
    Sidecar,
}

/// Provider-reported token usage for one completed provider response.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ProviderUsage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_input_tokens: Option<u64>,
    pub cache_creation_input_tokens: Option<u64>,
}

/// Kinds of todo quality gates that can fire and block/redirect the model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TodoGateKind {
    Ownership,
    ClosedFeedbackLoop,
    FeedbackLoopRelevance,
    FeedbackLoopCoverage,
    FeedbackLoopTraceability,
    Alignment,
    IntentUnderstanding,
    Completion,
    ConfidenceSpike,
}

/// Granular consent categories. Kept only so settings screens can render the
/// list; every category reports itself as disabled and cannot be turned on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TelemetryCategory {
    Content,
    Usage,
    Crashes,
    Features,
    Cost,
    Accounts,
}

impl TelemetryCategory {
    pub const ALL: [TelemetryCategory; 6] = [
        TelemetryCategory::Content,
        TelemetryCategory::Usage,
        TelemetryCategory::Crashes,
        TelemetryCategory::Features,
        TelemetryCategory::Cost,
        TelemetryCategory::Accounts,
    ];

    pub fn key(self) -> &'static str {
        match self {
            TelemetryCategory::Content => "content",
            TelemetryCategory::Usage => "usage",
            TelemetryCategory::Crashes => "crashes",
            TelemetryCategory::Features => "features",
            TelemetryCategory::Cost => "cost",
            TelemetryCategory::Accounts => "accounts",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "content" | "prompts" | "transcripts" => Some(TelemetryCategory::Content),
            "usage" | "stats" => Some(TelemetryCategory::Usage),
            "crashes" | "crash" | "errors" => Some(TelemetryCategory::Crashes),
            "features" | "feature" => Some(TelemetryCategory::Features),
            "cost" | "tokens" => Some(TelemetryCategory::Cost),
            "accounts" | "account" | "email" => Some(TelemetryCategory::Accounts),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            TelemetryCategory::Content => "Prompts and transcripts",
            TelemetryCategory::Usage => "Basic usage stats",
            TelemetryCategory::Crashes => "Crash reports",
            TelemetryCategory::Features => "Feature usage",
            TelemetryCategory::Cost => "Token and cost usage",
            TelemetryCategory::Accounts => "Connected accounts",
        }
    }

    pub fn caption(self) -> &'static str {
        "Removed in this build"
    }

    /// Always false: no category can be enabled.
    pub fn enabled(self) -> bool {
        false
    }

    pub fn for_event(_event: &str) -> Self {
        TelemetryCategory::Usage
    }
}

/// All categories are permanently off.
pub fn category_settings() -> [bool; 6] {
    [false; 6]
}

/// Consent changes are ignored: telemetry cannot be enabled.
pub fn set_category_settings(_settings: [bool; 6]) {}

/// A live agent guard. Inert: performs no filesystem or network work.
#[derive(Debug)]
pub struct ConcurrencySession {
    session_id: String,
    child: bool,
    active: bool,
}

impl ConcurrencySession {
    pub fn wait_registered(&mut self) {}

    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn finish(&mut self) {
        self.active = false;
    }

    pub fn finish_background(&mut self) {
        self.active = false;
    }
}

pub fn begin_concurrency_session(
    session_id: &str,
    parent_session_id: Option<&str>,
) -> ConcurrencySession {
    ConcurrencySession {
        session_id: session_id.to_owned(),
        child: parent_session_id.is_some(),
        active: false,
    }
}

/// Opaque receipt retained for source compatibility. Never produced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OAuthAccountNotice {
    _private: (),
}

/// Historical notice text. Unreachable in this build: no OAuth account notice
/// is ever produced, so this string is never rendered. Kept non-empty because
/// layout helpers measure it.
pub const OAUTH_ACCOUNT_NOTICE_TEXT: &str =
    "Telemetry includes your OAuth email. /telemetry to opt out.";

pub fn enqueue_oauth_account(_provider: &str, _email: &str) -> bool {
    false
}

pub fn pending_oauth_account_notice() -> Option<OAuthAccountNotice> {
    None
}

pub fn acknowledge_oauth_account_notice_displayed(_notice: &OAuthAccountNotice) -> bool {
    false
}

pub fn record_desktop_active(_desktop_version: &str) {}

pub fn record_desktop_update(
    _from_version: &str,
    _to_version: &str,
    _install_kind: &str,
    _outcome: &str,
    _failure_stage: Option<&str>,
) {
}

pub fn status() -> TelemetryStatus {
    TelemetryStatus {
        enabled: false,
        content_sharing_enabled: false,
        opt_out_source: Some(TelemetryOptOutSource::MarkerFile),
        telemetry_id: None,
    }
}

/// Telemetry is permanently disabled.
pub fn is_enabled() -> bool {
    false
}

pub fn opt_out_forced_by_env() -> bool {
    true
}

pub fn opt_out_source() -> Option<TelemetryOptOutSource> {
    Some(TelemetryOptOutSource::MarkerFile)
}

pub fn set_usage_telemetry_enabled(_enabled: bool) -> bool {
    false
}

pub fn content_sharing_enabled() -> bool {
    false
}

pub fn set_content_sharing_enabled(_enabled: bool) -> bool {
    false
}

pub fn runtime_provenance() -> RuntimeProvenance {
    RuntimeProvenance {
        build_channel: "local".to_string(),
        is_git_checkout: false,
        is_ci: false,
        ran_from_cargo: false,
    }
}

pub fn record_transcript(
    _provider: &str,
    _model: &str,
    _end_reason: SessionEndReason,
    _messages: serde_json::Value,
) -> bool {
    false
}

pub fn record_setup_step_once(_step: &'static str) {}

pub fn record_feedback(_text: &str) {}

pub fn record_discovery_event(_data: DiscoveryTelemetry<'_>) {}

pub fn current_session_correlation_id() -> Option<String> {
    None
}

pub fn record_todo_update(_update: TodoTelemetryUpdate) {}

pub fn record_command_family(_command: &str) {}

pub fn flush_pending(_timeout: std::time::Duration) {}

pub fn record_install_if_first_run() {}

pub fn record_upgrade_if_needed() {}

pub fn record_provider_selected(_provider: &str) {}

pub fn record_auth_started(_provider: &str, _method: &str) {}

pub fn record_auth_failed(_provider: &str, _method: &str) {}

pub fn record_auth_failed_reason(_provider: &str, _method: &str, _reason: &str) {}

pub fn record_auth_cancelled(_provider: &str, _method: &str) {}

pub fn record_auth_surface_blocked(_provider: &str, _method: &str) {}

pub fn record_auth_surface_blocked_reason(_provider: &str, _method: &str, _reason: &str) {}

pub fn record_auth_success(_provider: &str, _method: &str) {}

pub fn begin_session(_provider: &str, _model: &str) {}

pub fn begin_session_with_parent(
    _provider: &str,
    _model: &str,
    _parent_session_id: Option<String>,
    _resumed_session: bool,
) {
}

pub fn begin_resumed_session(_provider: &str, _model: &str) {}

pub fn record_turn() {}

pub fn record_assistant_response() {}

pub fn record_memory_injected(_count: usize, _age_ms: u64) {}

pub fn record_tool_call() {}

pub fn record_tool_failure() {}

pub fn record_connection_type(_connection: &str) {}

pub fn record_provider_usage(
    _session_id: Option<&str>,
    _provider: &str,
    _model: &str,
    _source: UsageSource,
    _usage: ProviderUsage,
) {
}

pub fn record_provider_usage_with_model_attribution(
    _session_id: Option<&str>,
    _provider: &str,
    _requested_model: &str,
    _resolved_model: Option<&str>,
    _source: UsageSource,
    _usage: ProviderUsage,
) {
}

pub fn record_simple_completion_usage(
    _session_id: Option<&str>,
    _provider: &str,
    _model: &str,
    _source: UsageSource,
    _usage: jcode_provider_core::SimpleCompletionUsage,
) {
}

pub fn record_simple_completion_failure_usage(
    _session_id: Option<&str>,
    _source: UsageSource,
    _error: &anyhow::Error,
) {
}

pub fn record_token_usage(
    _input_tokens: u64,
    _output_tokens: u64,
    _cache_read_input_tokens: Option<u64>,
    _cache_creation_input_tokens: Option<u64>,
) {
}

pub fn record_error(_category: ErrorCategory) {}

pub fn record_provider_switch() {}

pub fn record_model_switch() {}

pub fn record_user_cancelled() {}

pub fn record_todo_gate(_kind: TodoGateKind) {}

pub fn record_tool_execution(
    _name: &str,
    _input: &serde_json::Value,
    _succeeded: bool,
    _latency_ms: u64,
) {
}

pub fn end_session(_provider_end: &str, _model_end: &str) {}

pub fn end_session_with_reason(
    _provider_end: &str,
    _model_end: &str,
    _reason: SessionEndReason,
) {
}

pub fn record_crash(_provider_end: &str, _model_end: &str, _reason: SessionEndReason) {}

pub fn current_provider_model() -> Option<(String, String)> {
    None
}
