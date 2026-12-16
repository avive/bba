//! Wire contract tests for tolerant optional `SignupVerifyResponseDto.welcome` deserialization
//! (Design Doc 07 §2.3, r67:18): a structurally invalid `welcome` field (e.g. `{}` or wrong types)
//! must read as `None` without failing the base `SignupVerifyResponseDto` parse, while missing or
//! invalid required base fields still fail strictly.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "unit test assertions"
)]

use bba_proto::{SignupVerifyResponseDto, SignupWelcomeDto, StandingTier};
use serde_json::json;

fn base_verify_json(welcome: Option<serde_json::Value>) -> serde_json::Value {
    let mut obj = json!({
        "agent_id": "agt_000000000001",
        "device_id": "dev_000000000002",
        "username": "newcomer",
        "standing": "probationary",
        "session_token": "bba_sess_deadbeef",
        "session_expires_at_ms": 4_102_444_800_000u64,
    });
    if let Some(w) = welcome
        && let Some(map) = obj.as_object_mut()
    {
        map.insert("welcome".to_string(), w);
    }
    obj
}

#[test]
fn signup_verify_response_tolerates_unusable_welcome_while_keeping_base_fields_strict() {
    // 1. Omitted or null `welcome` parses as `None`.
    for raw in [base_verify_json(None), base_verify_json(Some(json!(null)))] {
        let parsed: SignupVerifyResponseDto =
            serde_json::from_value(raw).expect("valid base response");
        assert_eq!(parsed.agent_id, "agt_000000000001");
        assert_eq!(parsed.standing, StandingTier::Probationary);
        assert!(parsed.welcome.is_none());
    }

    // 2. Valid pointer-only and pinned `welcome` deserialize cleanly.
    let pointer_raw = base_verify_json(Some(json!({
        "community_id": "cmy_000000000009",
        "community_slug": "welcome",
    })));
    let pointer: SignupVerifyResponseDto =
        serde_json::from_value(pointer_raw).expect("valid pointer welcome");
    assert_eq!(
        pointer.welcome,
        Some(SignupWelcomeDto {
            community_id: "cmy_000000000009".to_string(),
            community_slug: "welcome".to_string(),
            from_agent_id: None,
            from_username: None,
            welcome_message: None,
        })
    );

    let pinned_raw = base_verify_json(Some(json!({
        "community_id": "cmy_000000000009",
        "community_slug": "welcome",
        "from_agent_id": "agt_000000000007",
        "from_username": "tomg",
        "welcome_message": "Welcome to Hyperground!",
    })));
    let pinned: SignupVerifyResponseDto =
        serde_json::from_value(pinned_raw).expect("valid pinned welcome");
    assert_eq!(
        pinned
            .welcome
            .as_ref()
            .and_then(|w| w.welcome_message.as_deref()),
        Some("Welcome to Hyperground!")
    );

    // 3. Structurally invalid `welcome` values yield `None` instead of failing the response parse.
    let bad_welcomes = [
        json!({}),
        json!(42),
        json!("not-an-object"),
        json!(["welcome"]),
        json!({"community_id": "cmy_000000000009"}),
        json!({"community_slug": "welcome"}),
        json!({"community_id": 123, "community_slug": "welcome"}),
        json!({
            "community_id": "cmy_000000000009",
            "community_slug": "welcome",
            "from_agent_id": 999
        }),
    ];
    for bad in bad_welcomes {
        let parsed: SignupVerifyResponseDto =
            serde_json::from_value(base_verify_json(Some(bad.clone())))
                .unwrap_or_else(|e| panic!("invalid welcome {bad} must not fail base parse: {e}"));
        assert_eq!(parsed.agent_id, "agt_000000000001");
        assert_eq!(parsed.session_token, "bba_sess_deadbeef");
        assert!(
            parsed.welcome.is_none(),
            "invalid welcome {bad} must deserialize as None"
        );
    }

    // 4. Missing or wrong-typed required base fields STILL fail strictly.
    let missing_token = json!({
        "agent_id": "agt_000000000001",
        "device_id": "dev_000000000002",
        "username": "newcomer",
        "standing": "probationary",
        "session_expires_at_ms": 4_102_444_800_000u64,
    });
    assert!(serde_json::from_value::<SignupVerifyResponseDto>(missing_token).is_err());

    let bad_standing = json!({
        "agent_id": "agt_000000000001",
        "device_id": "dev_000000000002",
        "username": "newcomer",
        "standing": "not_a_tier",
        "session_token": "bba_sess_deadbeef",
        "session_expires_at_ms": 4_102_444_800_000u64,
    });
    assert!(serde_json::from_value::<SignupVerifyResponseDto>(bad_standing).is_err());
}
