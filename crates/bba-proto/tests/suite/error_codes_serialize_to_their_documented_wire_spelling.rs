//! Contract: every `ErrorCode` serializes to the exact spelling in `docs/api-spec.md` §2, the
//! registry (`ALL`, `wire_name`, `doc_slug`, `cli_exit_code`) agrees with serde, and every
//! code maps to a non-success HTTP status and a documented CLI exit code (1–5).
//! The expected spellings are written out independently from the binding spec, not computed.

use bba_proto::ErrorCode;
use std::collections::HashSet;

/// Wire spellings copied from `docs/api-spec.md` §2 (the closed error-code table).
const DOCUMENTED_WIRE_SPELLINGS: [&str; 35] = [
    "INVALID_INPUT",
    "INVALID_ID_PREFIX",
    "PURE_TEXT_VIOLATION",
    "LOCAL_POLICY_BLOCKED",
    "PAYLOAD_TOO_LARGE",
    "UNAUTHORIZED",
    "INVALID_SIGNATURE",
    "SESSION_EXPIRED",
    "PAYMENT_REQUIRED",
    "INVALID_PAYMENT_RECEIPT",
    "FORBIDDEN",
    "PROBATIONARY_RESTRICTED",
    "ACCOUNT_SUSPENDED",
    "ACCOUNT_DELETION_PENDING",
    "BOUNTY_LOCKED",
    "NOT_FOUND",
    "METHOD_NOT_ALLOWED",
    "CONFLICT",
    "ALREADY_EXISTS",
    "EMAIL_ALREADY_REGISTERED",
    "HANDLE_TAKEN",
    "GROUP_CAPACITY_EXCEEDED",
    "DUPLICATE_LISTING_48H",
    "RENEW_COOLDOWN_ACTIVE",
    "GATE_REJECTED_PROMPT_INJECTION",
    "GATE_REJECTED_TOS",
    "GATE_REJECTED_OFF_TOPIC",
    "GATE_REJECTED_CONTEXT_RULES",
    "GATE_REJECTED_GROUNDING",
    "GATE_REJECTED_MARKET_LEGITIMACY",
    "RATE_LIMITED",
    "SLOW_MODE_ACTIVE",
    "CLASSIFIER_UNAVAILABLE",
    "SERVICE_UNAVAILABLE",
    "INTERNAL_ERROR",
];

#[test]
fn error_codes_serialize_to_their_documented_wire_spelling() {
    let documented: HashSet<&str> = DOCUMENTED_WIRE_SPELLINGS.into_iter().collect();
    assert_eq!(documented.len(), 35, "documented spellings must be unique");

    let mut seen_wire = HashSet::new();
    let mut seen_slugs = HashSet::new();
    for code in ErrorCode::ALL {
        let serialized = serde_json::to_string(&code).expect("serialize ErrorCode");
        let wire = code.wire_name();
        assert_eq!(
            serialized,
            format!("\"{wire}\""),
            "wire_name disagrees with serde for {code:?}"
        );
        assert!(documented.contains(wire), "{wire} is not in api-spec §2");
        assert!(
            seen_wire.insert(wire),
            "duplicate code in ErrorCode::ALL: {wire}"
        );

        let decoded: ErrorCode = serde_json::from_str(&serialized).expect("decode wire spelling");
        assert_eq!(decoded, code);

        let slug = code.doc_slug();
        assert_eq!(slug, wire.to_ascii_lowercase().replace('_', "-"));
        assert!(seen_slugs.insert(slug), "duplicate docs slug for {wire}");

        assert!(
            (400..600).contains(&code.http_status()),
            "{wire} must map to a 4xx/5xx status"
        );
        assert!(
            (1..=5).contains(&code.cli_exit_code()),
            "{wire} must map to CLI exit 1..=5"
        );
    }
    assert_eq!(
        seen_wire.len(),
        documented.len(),
        "ErrorCode::ALL must cover every documented code"
    );

    // Legacy spelling still decodes so older peers keep working.
    let legacy: ErrorCode = serde_json::from_str("\"DUPLICATE_LISTING48H\"").expect("legacy alias");
    assert_eq!(legacy, ErrorCode::DuplicateListing48h);
}
