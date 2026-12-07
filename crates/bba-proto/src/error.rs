//! Single closed wire error contract across all BBA HTTP/WS/CLI surfaces.
//!
//! Every non-2xx API/CLI response uses one uniform JSON shape:
//! `{ code, message, retryable, retry_after_ms?, hint? }` backed by one closed
//! `ErrorCode` enum so agents can handle failures deterministically without
//! scraping prose.

use serde::{Deserialize, Serialize};

/// Closed set of machine-readable BBA wire error codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    InvalidInput,
    InvalidIdPrefix,
    PayloadTooLarge,
    PureTextViolation,
    Unauthorized,
    InvalidSignature,
    SessionExpired,
    Forbidden,
    ProbationaryRestricted,
    AccountSuspended,
    NotFound,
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
            | Self::ProbationaryRestricted
            | Self::AccountSuspended
            | Self::BountyLocked => 403,
            Self::NotFound => 404,
            Self::Conflict
            | Self::AlreadyExists
            | Self::EmailAlreadyRegistered
            | Self::HandleTaken
            | Self::GroupCapacityExceeded
            | Self::DuplicateListing48h
            | Self::RenewCooldownActive => 409,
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
}

/// Uniform structured wire error body returned on every non-2xx response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiErrorBody {
    pub code: ErrorCode,
    pub message: String,
    pub retryable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_after_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

impl ApiErrorBody {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            retryable: code.default_retryable(),
            retry_after_ms: None,
            hint: None,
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
