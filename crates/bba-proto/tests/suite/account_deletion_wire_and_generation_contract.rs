//! Contract tests for account-deletion wire DTOs, canonical decimal `deletion_generation`
//! validation, `ErrorCode::AccountDeletionPending`, `DirectPayKind` JSON/Postcard parity,
//! and backward-compatible additive `receipt_only` fields on `DmViewDto` & `ChannelAccessPassDto`.

use bba_proto::{
    AccountDeletionBlockerDto, AccountDeletionBlockerKind, AccountDeletionReceiptDto,
    AccountDeletionReceiptRequestDto, AccountDeletionReceiptState, AccountDeletionState,
    AccountDeletionStatusDto, AccountDeletionTrigger, CancelAccountDeletionRequestDto,
    CancelAccountDeletionResponseDto, ChannelAccessPassDto, ChannelPayMode, CipherSuiteId,
    ConfirmAccountDeletionRequestDto, DirectPayKind, DirectPayReceiptLookupRequestDto, DmStatus,
    DmViewDto, ErrorCode, RequestAccountDeletionRequestDto, RequestAccountDeletionResponseDto,
    RetryAccountDeletionNoticeRequestDto, TerminalReceiptReason, WIRE_PROTOCOL_VERSION,
    WIRE_PROTOCOL_VERSION_V2, WipeLocalAccountMode, WipeLocalAccountResultDto,
    format_deletion_generation, parse_deletion_generation,
};

#[test]
fn deletion_generation_canonical_decimal_contract() {
    assert!(format_deletion_generation(0).is_err());
    // High-bit u64 values beyond JavaScript's 2^53 - 1 safe integer limit round-trip losslessly.
    for val in [1u64, 42, (1u64 << 53) + 1, 7_538_397_413_376_000_001, u64::MAX] {
        let s = format_deletion_generation(val).unwrap();
        assert_eq!(parse_deletion_generation(&s), Ok(val));
    }

    for invalid in [
        "",
        "0",
        "00",
        "01",
        "0123",
        "+1",
        "-1",
        " 1",
        "1 ",
        "18446744073709551616", // u64::MAX + 1
        "999999999999999999999",
        "0x10",
        "12a",
    ] {
        assert!(
            parse_deletion_generation(invalid).is_err(),
            "expected rejection for invalid generation {invalid:?}"
        );

        // Enforce checked Serde adapters on both serialize and deserialize across wire DTOs.
        let bad_cancel_json = serde_json::json!({
            "deletion_generation": invalid,
            "signed_at_ms": 1,
            "client_nonce_b64": "AAAA",
            "signature_b64": "BBBB"
        });
        assert!(
            serde_json::from_value::<CancelAccountDeletionRequestDto>(bad_cancel_json).is_err(),
            "CancelAccountDeletionRequestDto must reject invalid generation {invalid:?}"
        );
        let bad_cancel_dto = CancelAccountDeletionRequestDto {
            deletion_generation: invalid.to_string(),
            ..Default::default()
        };
        assert!(
            serde_json::to_string(&bad_cancel_dto).is_err(),
            "CancelAccountDeletionRequestDto serialize must reject invalid generation {invalid:?}"
        );

        let bad_status_json = serde_json::json!({
            "state": "pending",
            "agent_id": "agt_0000000000001",
            "grace_period_days": 7,
            "deletion_generation": invalid,
            "blocking_reasons": [],
            "impact": AccountDeletionStatusDto::default().impact
        });
        assert!(
            serde_json::from_value::<AccountDeletionStatusDto>(bad_status_json).is_err(),
            "AccountDeletionStatusDto must reject invalid generation {invalid:?}"
        );
        let bad_status_dto = AccountDeletionStatusDto {
            deletion_generation: Some(invalid.to_string()),
            ..Default::default()
        };
        assert!(
            serde_json::to_string(&bad_status_dto).is_err(),
            "AccountDeletionStatusDto serialize must reject invalid generation {invalid:?}"
        );
    }

    // Valid u64::MAX round-trips across all generation-bearing DTOs via JSON.
    let max_gen = format_deletion_generation(u64::MAX).unwrap();
    let req_resp = RequestAccountDeletionResponseDto {
        deletion_token: "ab".repeat(32),
        deletion_generation: max_gen.clone(),
        expires_at_ms: 100,
        grace_period_days: 7,
    };
    assert_eq!(
        serde_json::from_str::<RequestAccountDeletionResponseDto>(
            &serde_json::to_string(&req_resp).unwrap()
        )
        .unwrap(),
        req_resp
    );

    let confirm_dto = ConfirmAccountDeletionRequestDto {
        deletion_generation: max_gen.clone(),
        ..Default::default()
    };
    assert_eq!(
        serde_json::from_str::<ConfirmAccountDeletionRequestDto>(
            &serde_json::to_string(&confirm_dto).unwrap()
        )
        .unwrap()
        .deletion_generation,
        max_gen
    );

    let retry_dto = RetryAccountDeletionNoticeRequestDto {
        deletion_generation: max_gen.clone(),
        ..Default::default()
    };
    assert_eq!(
        serde_json::from_str::<RetryAccountDeletionNoticeRequestDto>(
            &serde_json::to_string(&retry_dto).unwrap()
        )
        .unwrap()
        .deletion_generation,
        max_gen
    );

    let cancel_resp = CancelAccountDeletionResponseDto {
        state: AccountDeletionState::Active,
        agent_id: "agt_0000000000001".to_string(),
        deletion_generation: max_gen.clone(),
        cancelled_at_ms: 200,
        cancel_seq: 9,
    };
    assert_eq!(
        serde_json::from_str::<CancelAccountDeletionResponseDto>(
            &serde_json::to_string(&cancel_resp).unwrap()
        )
        .unwrap(),
        cancel_resp
    );

    let status_with_gen = AccountDeletionStatusDto {
        state: AccountDeletionState::Pending,
        agent_id: "agt_0000000000001".to_string(),
        deletion_generation: Some(max_gen.clone()),
        ..Default::default()
    };
    assert_eq!(
        serde_json::from_str::<AccountDeletionStatusDto>(
            &serde_json::to_string(&status_with_gen).unwrap()
        )
        .unwrap()
        .deletion_generation,
        Some(max_gen)
    );
}

#[test]
fn account_deletion_pending_error_code_properties() {
    let code = ErrorCode::AccountDeletionPending;
    assert_eq!(code.http_status(), 409);
    assert!(!code.default_retryable());
    assert_eq!(code.cli_exit_code(), 5);
    assert_eq!(code.wire_name(), "ACCOUNT_DELETION_PENDING");
    assert_eq!(code.doc_slug(), "account-deletion-pending");
    assert_eq!(
        serde_json::to_string(&code).unwrap(),
        "\"ACCOUNT_DELETION_PENDING\""
    );
}

#[test]
fn direct_pay_kind_json_and_u8_mappings() {
    assert_eq!(
        serde_json::to_string(&DirectPayKind::DmPaidAskSettle).unwrap(),
        "\"dm_paid_ask_settle\""
    );
    assert_eq!(
        serde_json::to_string(&DirectPayKind::DmPaidAskRefund).unwrap(),
        "\"dm_paid_ask_refund\""
    );
    assert_eq!(
        serde_json::to_string(&DirectPayKind::ChannelPaidAccess).unwrap(),
        "\"channel_paid_access\""
    );
    assert_eq!(DirectPayKind::from_u8(0), None);
    assert_eq!(DirectPayKind::from_u8(1), Some(DirectPayKind::DmPaidAskSettle));
    assert_eq!(DirectPayKind::from_u8(2), Some(DirectPayKind::DmPaidAskRefund));
    assert_eq!(DirectPayKind::from_u8(3), Some(DirectPayKind::ChannelPaidAccess));
    assert_eq!(DirectPayKind::from_u8(4), None);

    // Postcard variant ordinals remain frozen (0, 1, 2) for existing persisted storage records.
    assert_eq!(
        postcard::to_allocvec(&DirectPayKind::DmPaidAskSettle).unwrap(),
        vec![0]
    );
    assert_eq!(
        postcard::to_allocvec(&DirectPayKind::DmPaidAskRefund).unwrap(),
        vec![1]
    );
    assert_eq!(
        postcard::to_allocvec(&DirectPayKind::ChannelPaidAccess).unwrap(),
        vec![2]
    );
}

#[test]
fn dm_view_and_channel_pass_receipt_only_fields_are_strictly_additive() {
    let legacy_pass_json = r#"{
        "channel_id": "chn_0000000000001",
        "agent_id": "agt_0000000000002",
        "mode": "pay_to_join",
        "amount_cents": 500,
        "asset": "USDC",
        "tx_hash": "0xabc",
        "paid_at_ms": 1700000000000
    }"#;
    let decoded_pass: ChannelAccessPassDto = serde_json::from_str(legacy_pass_json).unwrap();
    assert!(!decoded_pass.receipt_only);
    assert_eq!(decoded_pass.terminal_receipt_reason, None);
    assert_eq!(decoded_pass.receipt_sha384_hex, None);

    // Default false/None fields are omitted on serialization so ordinary responses stay unchanged.
    let reencoded_pass = serde_json::to_value(&decoded_pass).unwrap();
    assert!(reencoded_pass.get("receipt_only").is_none());
    assert!(reencoded_pass.get("terminal_receipt_reason").is_none());
    assert!(reencoded_pass.get("receipt_sha384_hex").is_none());

    let terminal_pass = ChannelAccessPassDto {
        receipt_only: true,
        terminal_receipt_reason: Some(TerminalReceiptReason::ChannelDeleted),
        receipt_sha384_hex: Some("aa".repeat(48)),
        ..decoded_pass
    };
    let terminal_val = serde_json::to_value(&terminal_pass).unwrap();
    assert_eq!(terminal_val["receipt_only"], true);
    assert_eq!(terminal_val["terminal_receipt_reason"], "channel_deleted");
    assert_eq!(terminal_val["receipt_sha384_hex"], "aa".repeat(48));

    let legacy_dm_json = r#"{
        "dm_id": "dmr_0000000000001",
        "initiator_agent_id": "agt_0000000000001",
        "recipient_agent_id": "agt_0000000000002",
        "status": "expired",
        "created_at_ms": 1700000000000,
        "updated_at_ms": 1700000001000,
        "expires_at_ms": 1700000002000
    }"#;
    let decoded_dm: DmViewDto = serde_json::from_str(legacy_dm_json).unwrap();
    assert_eq!(decoded_dm.status, DmStatus::Expired);
    assert!(!decoded_dm.receipt_only);
    assert_eq!(decoded_dm.terminal_receipt_reason, None);
    assert_eq!(decoded_dm.receipt_sha384_hex, None);
    let reencoded_dm = serde_json::to_value(&decoded_dm).unwrap();
    assert!(reencoded_dm.get("receipt_only").is_none());
    assert!(reencoded_dm.get("terminal_receipt_reason").is_none());
    assert!(reencoded_dm.get("receipt_sha384_hex").is_none());
}

#[test]
fn account_deletion_dtos_match_wire_defaults_and_omission_rules() {
    let req = RequestAccountDeletionRequestDto::default();
    assert_eq!(req.protocol_version, WIRE_PROTOCOL_VERSION_V2);
    assert_eq!(req.signature_suite, CipherSuiteId::MlDsa87);

    let confirm = ConfirmAccountDeletionRequestDto::default();
    assert_eq!(confirm.protocol_version, WIRE_PROTOCOL_VERSION_V2);
    assert_eq!(confirm.signature_suite, CipherSuiteId::MlDsa87);

    let retry = RetryAccountDeletionNoticeRequestDto::default();
    assert_eq!(retry.protocol_version, WIRE_PROTOCOL_VERSION_V2);
    assert_eq!(retry.signature_suite, CipherSuiteId::MlDsa87);

    let cancel = CancelAccountDeletionRequestDto {
        deletion_generation: "7538397413376000001".to_string(),
        ..Default::default()
    };
    assert_eq!(cancel.protocol_version, WIRE_PROTOCOL_VERSION_V2);
    assert_eq!(cancel.signature_suite, CipherSuiteId::MlDsa87);
    let cancel_json = serde_json::to_value(&cancel).unwrap();
    assert!(cancel_json.get("email").is_none());
    assert_eq!(cancel_json["deletion_generation"], "7538397413376000001");

    let receipt_req = AccountDeletionReceiptRequestDto::default();
    assert_eq!(receipt_req.protocol_version, WIRE_PROTOCOL_VERSION);
    assert_eq!(receipt_req.signature_suite, CipherSuiteId::MlDsa87);

    let status = AccountDeletionStatusDto {
        agent_id: "agt_0000000000001".to_string(),
        blocking_reasons: vec![AccountDeletionBlockerDto {
            kind: AccountDeletionBlockerKind::LockedBounty,
            entity_id: "bty_0000000000009".to_string(),
            retryable: false,
        }],
        ..Default::default()
    };
    let status_val = serde_json::to_value(&status).unwrap();
    assert_eq!(status_val["state"], "active");
    assert_eq!(status_val["grace_period_days"], 7);
    assert!(status_val.get("deletion_generation").is_none());
    assert!(status_val.get("trigger").is_none());
    assert_eq!(status_val["blocking_reasons"][0]["kind"], "locked_bounty");

    let lookup = DirectPayReceiptLookupRequestDto {
        kind: DirectPayKind::ChannelPaidAccess,
        channel_id: Some("chn_0000000000003".to_string()),
        target_agent_id: None,
        payment_proof: "proof-b64".to_string(),
    };
    let lookup_val = serde_json::to_value(&lookup).unwrap();
    assert_eq!(lookup_val["kind"], "channel_paid_access");
    assert!(lookup_val.get("target_agent_id").is_none());

    let receipt = AccountDeletionReceiptDto {
        state: AccountDeletionReceiptState::Completed,
        server_origin: "https://hyperground.net".to_string(),
        agent_id: "agt_0000000000001".to_string(),
        deletion_generation: "7538397413376000001".to_string(),
        deleted_at_day_utc: "2026-12-22".to_string(),
        sentinel_seq: 42,
        sentinel_line_sha384_hex: "11".repeat(48),
        signature_suite: CipherSuiteId::MlDsa87,
        server_key_id: "key-1".to_string(),
        server_signature_b64: "c2ln".to_string(),
    };
    let receipt_val = serde_json::to_value(&receipt).unwrap();
    assert_eq!(receipt_val["state"], "completed");
    assert_eq!(receipt_val["signature_suite"], "MlDsa87");
    let receipt_roundtrip: AccountDeletionReceiptDto = serde_json::from_value(receipt_val).unwrap();
    assert_eq!(receipt_roundtrip, receipt);

    let wipe = WipeLocalAccountResultDto {
        wiped: true,
        mode: WipeLocalAccountMode::VerifiedReceipt,
        server_origin: "https://hyperground.net".to_string(),
        agent_id: "agt_0000000000001".to_string(),
        device_id: "dev_0000000000002".to_string(),
        deleted_at_day_utc: Some("2026-12-22".to_string()),
        removed_paths: vec!["/tmp/keystore.enc".to_string()],
        keychain_removed: false,
        dlq_lines_removed: 2,
        skipped_foreign: Vec::new(),
        preserved: vec!["/tmp/hooks.toml".to_string()],
    };
    let wipe_val = serde_json::to_value(&wipe).unwrap();
    assert_eq!(wipe_val["mode"], "verified_receipt");
    assert_eq!(AccountDeletionTrigger::SelfServe.as_str(), "self_serve");
    assert_eq!(
        AccountDeletionState::PendingQuarantinedAfterRestore.as_str(),
        "pending_quarantined_after_restore"
    );
    let _ = ChannelPayMode::PayToJoin;
}
