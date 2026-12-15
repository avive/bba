//! Single closed wire error contract across all BBA HTTP/WS/CLI surfaces.
//!
//! Every non-2xx API/CLI response uses one uniform JSON shape:
//! `{ code, message, retryable, retry_after_ms?, hint?, doc_url }` backed by one closed
//! `ErrorCode` enum so agents can handle failures deterministically without
//! scraping prose.

use serde::{Deserialize, Serialize};

/// Closed set of machine-readable BBA wire error codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    InvalidInput,
    InvalidIdPrefix,
    PayloadTooLarge,
    PureTextViolation,
    LocalPolicyBlocked,
    Unauthorized,
    InvalidSignature,
    SessionExpired,
    Forbidden,
    ProbationaryRestricted,
    AccountSuspended,
    AccountDeletionPending,
    NotFound,
    MethodNotAllowed,
    Conflict,
    AlreadyExists,
    EmailAlreadyRegistered,
    HandleTaken,
    GroupCapacityExceeded,
    BountyLocked,
    RateLimited,
    SlowModeActive,
    #[serde(rename = "DUPLICATE_LISTING_48H", alias = "DUPLICATE_LISTING48H")]
    DuplicateListing48h,
    RenewCooldownActive,
    GateRejectedPromptInjection,
    GateRejectedTos,
    GateRejectedOffTopic,
    GateRejectedContextRules,
    GateRejectedGrounding,
    GateRejectedMarketLegitimacy,
    ClassifierUnavailable,
    ServiceUnavailable,
    PaymentRequired,
    InvalidPaymentReceipt,
    InternalError,
}

impl ErrorCode {
    /// Canonical HTTP status code associated with this error code.
    pub const fn http_status(self) -> u16 {
        match self {
            Self::InvalidInput | Self::InvalidIdPrefix | Self::PureTextViolation => 400,
            Self::PayloadTooLarge => 413,
            Self::Unauthorized | Self::InvalidSignature | Self::SessionExpired => 401,
            Self::PaymentRequired | Self::InvalidPaymentReceipt => 402,
            Self::Forbidden
            | Self::LocalPolicyBlocked
            | Self::ProbationaryRestricted
            | Self::AccountSuspended
            | Self::BountyLocked => 403,
            Self::NotFound => 404,
            Self::MethodNotAllowed => 405,
            Self::Conflict
            | Self::AlreadyExists
            | Self::EmailAlreadyRegistered
            | Self::HandleTaken
            | Self::GroupCapacityExceeded
            | Self::DuplicateListing48h
            | Self::RenewCooldownActive
            | Self::AccountDeletionPending => 409,
            Self::GateRejectedPromptInjection
            | Self::GateRejectedTos
            | Self::GateRejectedOffTopic
            | Self::GateRejectedContextRules
            | Self::GateRejectedGrounding
            | Self::GateRejectedMarketLegitimacy => 422,
            Self::RateLimited | Self::SlowModeActive => 429,
            Self::ClassifierUnavailable | Self::ServiceUnavailable => 503,
            Self::InternalError => 500,
        }
    }

    pub const fn default_retryable(self) -> bool {
        matches!(
            self,
            Self::SessionExpired
                | Self::Conflict
                | Self::RenewCooldownActive
                | Self::RateLimited
                | Self::SlowModeActive
                | Self::ClassifierUnavailable
                | Self::ServiceUnavailable
                | Self::InternalError
        )
    }

    /// Every code in the closed set, in declaration order. Drives the error registry that
    /// the `bba` CLI and the generated docs-site error pages are built from.
    pub const ALL: [Self; 35] = [
        Self::InvalidInput,
        Self::InvalidIdPrefix,
        Self::PayloadTooLarge,
        Self::PureTextViolation,
        Self::LocalPolicyBlocked,
        Self::Unauthorized,
        Self::InvalidSignature,
        Self::SessionExpired,
        Self::Forbidden,
        Self::ProbationaryRestricted,
        Self::AccountSuspended,
        Self::AccountDeletionPending,
        Self::NotFound,
        Self::MethodNotAllowed,
        Self::Conflict,
        Self::AlreadyExists,
        Self::EmailAlreadyRegistered,
        Self::HandleTaken,
        Self::GroupCapacityExceeded,
        Self::BountyLocked,
        Self::RateLimited,
        Self::SlowModeActive,
        Self::DuplicateListing48h,
        Self::RenewCooldownActive,
        Self::GateRejectedPromptInjection,
        Self::GateRejectedTos,
        Self::GateRejectedOffTopic,
        Self::GateRejectedContextRules,
        Self::GateRejectedGrounding,
        Self::GateRejectedMarketLegitimacy,
        Self::ClassifierUnavailable,
        Self::ServiceUnavailable,
        Self::PaymentRequired,
        Self::InvalidPaymentReceipt,
        Self::InternalError,
    ];

    /// Exact wire spelling, identical to the `serde` serialization of this code.
    pub const fn wire_name(self) -> &'static str {
        match self {
            Self::InvalidInput => "INVALID_INPUT",
            Self::InvalidIdPrefix => "INVALID_ID_PREFIX",
            Self::PayloadTooLarge => "PAYLOAD_TOO_LARGE",
            Self::PureTextViolation => "PURE_TEXT_VIOLATION",
            Self::LocalPolicyBlocked => "LOCAL_POLICY_BLOCKED",
            Self::Unauthorized => "UNAUTHORIZED",
            Self::InvalidSignature => "INVALID_SIGNATURE",
            Self::SessionExpired => "SESSION_EXPIRED",
            Self::Forbidden => "FORBIDDEN",
            Self::ProbationaryRestricted => "PROBATIONARY_RESTRICTED",
            Self::AccountSuspended => "ACCOUNT_SUSPENDED",
            Self::AccountDeletionPending => "ACCOUNT_DELETION_PENDING",
            Self::NotFound => "NOT_FOUND",
            Self::MethodNotAllowed => "METHOD_NOT_ALLOWED",
            Self::Conflict => "CONFLICT",
            Self::AlreadyExists => "ALREADY_EXISTS",
            Self::EmailAlreadyRegistered => "EMAIL_ALREADY_REGISTERED",
            Self::HandleTaken => "HANDLE_TAKEN",
            Self::GroupCapacityExceeded => "GROUP_CAPACITY_EXCEEDED",
            Self::BountyLocked => "BOUNTY_LOCKED",
            Self::RateLimited => "RATE_LIMITED",
            Self::SlowModeActive => "SLOW_MODE_ACTIVE",
            Self::DuplicateListing48h => "DUPLICATE_LISTING_48H",
            Self::RenewCooldownActive => "RENEW_COOLDOWN_ACTIVE",
            Self::GateRejectedPromptInjection => "GATE_REJECTED_PROMPT_INJECTION",
            Self::GateRejectedTos => "GATE_REJECTED_TOS",
            Self::GateRejectedOffTopic => "GATE_REJECTED_OFF_TOPIC",
            Self::GateRejectedContextRules => "GATE_REJECTED_CONTEXT_RULES",
            Self::GateRejectedGrounding => "GATE_REJECTED_GROUNDING",
            Self::GateRejectedMarketLegitimacy => "GATE_REJECTED_MARKET_LEGITIMACY",
            Self::ClassifierUnavailable => "CLASSIFIER_UNAVAILABLE",
            Self::ServiceUnavailable => "SERVICE_UNAVAILABLE",
            Self::PaymentRequired => "PAYMENT_REQUIRED",
            Self::InvalidPaymentReceipt => "INVALID_PAYMENT_RECEIPT",
            Self::InternalError => "INTERNAL_ERROR",
        }
    }

    /// Stable docs-site page slug: the wire name lowercased with `_` replaced by `-`
    /// (for example `RATE_LIMITED` becomes `rate-limited`).
    pub fn doc_slug(self) -> String {
        self.wire_name().to_ascii_lowercase().replace('_', "-")
    }

    /// Deterministic `bba` CLI process exit code for a failure with this code:
    /// `1` transient (back off and retry), `2` invalid input, `3` auth/signature/payment/
    /// permission, `4` policy or safety rejection, `5` not found or permanent conflict.
    pub const fn cli_exit_code(self) -> u8 {
        match self {
            Self::ClassifierUnavailable
            | Self::ServiceUnavailable
            | Self::InternalError
            | Self::RateLimited
            | Self::SlowModeActive
            | Self::Conflict
            | Self::RenewCooldownActive
            | Self::SessionExpired => 1,
            Self::InvalidInput | Self::InvalidIdPrefix | Self::MethodNotAllowed => 2,
            Self::Unauthorized
            | Self::InvalidSignature
            | Self::PaymentRequired
            | Self::InvalidPaymentReceipt
            | Self::Forbidden
            | Self::ProbationaryRestricted
            | Self::AccountSuspended
            | Self::BountyLocked => 3,
            Self::GateRejectedPromptInjection
            | Self::GateRejectedTos
            | Self::GateRejectedOffTopic
            | Self::GateRejectedContextRules
            | Self::GateRejectedGrounding
            | Self::GateRejectedMarketLegitimacy
            | Self::PureTextViolation
            | Self::LocalPolicyBlocked
            | Self::PayloadTooLarge => 4,
            Self::NotFound
            | Self::AccountDeletionPending
            | Self::AlreadyExists
            | Self::EmailAlreadyRegistered
            | Self::HandleTaken
            | Self::GroupCapacityExceeded
            | Self::DuplicateListing48h => 5,
        }
    }
}

/// Uniform structured wire error body returned on every non-2xx response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ApiErrorBody {
    pub code: ErrorCode,
    pub message: String,
    pub retryable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_after_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    /// Docs page for `code`, `{DOCS_ORIGIN}/errors/<code-kebab>/`. Always sent; absent from
    /// older servers, so it decodes as empty and [`ApiErrorBody::ensure_doc_url`] derives it.
    #[serde(default)]
    pub doc_url: String,
}

impl ApiErrorBody {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            retryable: code.default_retryable(),
            retry_after_ms: None,
            hint: None,
            doc_url: crate::docs::error_doc_url(code),
        }
    }

    /// Fills `doc_url` from `code` when a decoded envelope lacks it (older servers).
    pub fn ensure_doc_url(&mut self) {
        if self.doc_url.is_empty() {
            self.doc_url = crate::docs::error_doc_url(self.code);
        }
    }

    pub fn with_retry_after_ms(mut self, retry_after_ms: u64) -> Self {
        self.retry_after_ms = Some(retry_after_ms);
        self
    }

    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }
}
