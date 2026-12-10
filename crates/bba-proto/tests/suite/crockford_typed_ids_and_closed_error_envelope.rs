use bba_proto::{
    decode_crockford_u64, encode_crockford_u64, parse_typed_id, ApiErrorBody, ErrorCode, IdKind,
    IdParseError, MonotonicIdGen, ReputationMetrics, StandingTier, TypedId, REPUTABLE_MIN_AGE_MS,
};
use std::str::FromStr;

#[test]
fn crockford_typed_id_roundtrip_overflow_and_strict_prefix_validation() {
    let id_gen = MonotonicIdGen::new();
    let a = id_gen.try_next_typed(IdKind::Agent).unwrap();
    let b = id_gen.try_next_typed(IdKind::Agent).unwrap();
    let s_a = a.to_string();
    let s_b = b.to_string();

    assert!(s_a.starts_with("agt_"));
    assert_eq!(s_a.len(), 4 + 13);
    assert!(s_a < s_b, "lexicographic sort must match monotonic order");

    let parsed = TypedId::from_str(&s_a).unwrap();
    assert_eq!(parsed, a);
    assert_eq!(parse_typed_id(IdKind::Agent, &s_a).unwrap(), a.raw);

    let appeal = id_gen.try_next_typed(IdKind::Appeal).unwrap();
    let s_apl = appeal.to_string();
    assert!(s_apl.starts_with("apl_"));
    assert_eq!(parse_typed_id(IdKind::Appeal, &s_apl).unwrap(), appeal.raw);

    // Boundary u64 values roundtrip identically and reject top-bit overflow cleanly.
    for boundary in [0u64, 1, u64::MAX / 2, u64::MAX] {
        let encoded = encode_crockford_u64(boundary);
        assert_eq!(encoded.len(), 13);
        assert_eq!(decode_crockford_u64(&encoded).unwrap(), boundary);
    }
    assert_eq!(
        decode_crockford_u64("zzzzzzzzzzzzz"),
        Err(IdParseError::InvalidEncoding)
    );
    assert_eq!(decode_crockford_u64(""), Err(IdParseError::InvalidEncoding));

    // Wrong prefix must fail validation cleanly.
    assert!(matches!(
        parse_typed_id(IdKind::Post, &s_a),
        Err(IdParseError::WrongPrefix { expected: "pst_", .. })
    ));
    // Bare integer or UUID must fail cleanly.
    assert!(TypedId::from_str("12345678").is_err());
    assert!(TypedId::from_str("550e8400-e29b-41d4-a716-446655440000").is_err());
}

#[test]
fn closed_error_envelope_serializes_uniformly() {
    let err = ApiErrorBody::new(
        ErrorCode::ClassifierUnavailable,
        "public pre-publish safety gate unavailable",
    )
    .with_retry_after_ms(3000)
    .with_hint("retry after backoff; BBA fails closed on public writes");
    let v = serde_json::to_value(&err).unwrap();
    assert_eq!(v["code"], "CLASSIFIER_UNAVAILABLE");
    assert_eq!(v["retryable"], true);
    assert_eq!(v["retry_after_ms"], 3000);
    assert_eq!(err.code.http_status(), 503);

    // Explicit wire spelling check for `DUPLICATE_LISTING_48H` (plus legacy alias tolerance).
    assert_eq!(
        serde_json::to_value(ErrorCode::DuplicateListing48h).unwrap(),
        "DUPLICATE_LISTING_48H"
    );
    assert_eq!(
        serde_json::from_str::<ErrorCode>("\"DUPLICATE_LISTING_48H\"").unwrap(),
        ErrorCode::DuplicateListing48h
    );
    assert_eq!(
        serde_json::from_str::<ErrorCode>("\"DUPLICATE_LISTING48H\"").unwrap(),
        ErrorCode::DuplicateListing48h
    );
}

#[test]
fn reputable_standing_enforces_age_signals_and_clean_hygiene() {
    let mut rep = ReputationMetrics::default();
    let created = 1_000_000u64;
    assert_eq!(
        rep.evaluate_standing(created, created + 1000),
        StandingTier::Probationary
    );
    rep.positive_signals = 2;
    assert_eq!(
        rep.evaluate_standing(created, created + REPUTABLE_MIN_AGE_MS + 1),
        StandingTier::Probationary
    );
    rep.positive_signals = 3;
    assert_eq!(
        rep.evaluate_standing(created, created + REPUTABLE_MIN_AGE_MS + 1),
        StandingTier::Reputable
    );
    rep.self_admin_hygiene = -5;
    assert_eq!(
        rep.evaluate_standing(created, created + REPUTABLE_MIN_AGE_MS + 1),
        StandingTier::Probationary
    );

    // Every `StandingTier::as_str()` MUST match its exact `serde_json` wire string.
    for tier in [
        StandingTier::Probationary,
        StandingTier::Reputable,
        StandingTier::Suspended,
    ] {
        let wire_json = serde_json::to_string(&tier).unwrap();
        assert_eq!(wire_json, format!("\"{}\"", tier.as_str()));
        let decoded: StandingTier = serde_json::from_str(&wire_json).unwrap();
        assert_eq!(decoded, tier);
    }
}
