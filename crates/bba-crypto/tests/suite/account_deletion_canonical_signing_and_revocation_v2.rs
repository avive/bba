//! Golden layout and cryptographic round-trip tests for account-deletion signing builders,
//! proof-payload verifiers, deletion receipt verification, and `bba-revocation-log-v2`.

use bba_crypto::{
    ACCOUNT_DELETE_CANCEL_OPERATOR_V1_DOMAIN, ACCOUNT_DELETE_CANCEL_V2_DOMAIN,
    ACCOUNT_DELETE_CONFIRM_V2_DOMAIN, ACCOUNT_DELETE_OPERATOR_V1_DOMAIN,
    ACCOUNT_DELETE_REQUEST_V2_DOMAIN, ACCOUNT_DELETE_RETRY_NOTICE_V2_DOMAIN,
    ACCOUNT_DELETE_SCHEDULED_OPERATOR_V2_DOMAIN, ACCOUNT_DELETION_RECEIPT_REQUEST_V1_DOMAIN,
    ACCOUNT_DELETION_RECEIPT_V1_DOMAIN, AccountDeletionReceiptV1SignInput,
    OPERATOR_DELETE_ABORT_NOTICE_DELIVERY_TIMEOUT, OPERATOR_DELETE_AUTHZ_MAILBOX_ROUNDTRIP,
    OPERATOR_DELETE_REASON_OWNER_PRIVACY_EMAIL, OperatorAccountDeleteScheduleV2Input,
    REVOCATION_SOURCE_DELETE_CANCEL_OPERATOR_V1, REVOCATION_SOURCE_DELETE_CANCEL_SELF_V2,
    REVOCATION_SOURCE_DELETE_OPERATOR_V1, REVOCATION_SOURCE_DELETE_SCHEDULED_OPERATOR_V2,
    REVOCATION_SOURCE_DELETE_SCHEDULED_SELF_V2, REVOCATION_SOURCE_DELETE_SELF_V2,
    RevocationLogV2SignInput, RootIdentity, VerifiedAccountDeletionProofPayload,
    account_delete_code_sha384, account_delete_token_sha384,
    canonical_account_delete_cancel_operator_v1_bytes, canonical_account_delete_cancel_v2_bytes,
    canonical_account_delete_confirm_v2_bytes, canonical_account_delete_operator_v1_bytes,
    canonical_account_delete_request_v2_bytes, canonical_account_delete_retry_notice_v2_bytes,
    canonical_account_delete_scheduled_operator_v2_bytes,
    canonical_account_deletion_receipt_request_v1_bytes,
    canonical_account_deletion_receipt_v1_bytes, canonical_revocation_log_v2_bytes, sha384,
    verify_account_deletion_proof_payload, verify_account_deletion_receipt_v1,
};
use bba_proto::CipherSuiteId;

fn expected_lp(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
    out.extend_from_slice(bytes);
}

fn expected_opt_u64(out: &mut Vec<u8>, value: Option<u64>) {
    match value {
        Some(v) => {
            out.push(1);
            out.extend_from_slice(&v.to_be_bytes());
        }
        None => out.push(0),
    }
}

fn expected_hdr(domain: &[u8], version: u16, suite: u16) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(domain);
    out.push(0);
    out.extend_from_slice(&version.to_be_bytes());
    out.extend_from_slice(&suite.to_be_bytes());
    out
}

#[test]
fn canonical_self_serve_and_receipt_signing_headers_and_domain_separation() {
    let nonce = [0xA5u8; 16];
    let token_hex = "0123456789abcdef".repeat(4);
    let token_sha = account_delete_token_sha384(&token_hex);
    assert_eq!(token_sha, sha384(token_hex.as_bytes()));

    let req_bytes = canonical_account_delete_request_v2_bytes(
        CipherSuiteId::MlDsa87,
        42,
        "alice",
        "alice@example.com",
        1_700_000_000_000,
        &nonce,
    );
    let mut expected_req = expected_hdr(b"bba-account-delete-request-v2", 2, 0x0101);
    expected_req.extend_from_slice(&42u64.to_be_bytes());
    expected_lp(&mut expected_req, b"alice");
    expected_lp(&mut expected_req, b"alice@example.com");
    expected_req.extend_from_slice(&1_700_000_000_000u64.to_be_bytes());
    expected_lp(&mut expected_req, &nonce);
    assert_eq!(req_bytes, expected_req);
    assert_eq!(
        ACCOUNT_DELETE_REQUEST_V2_DOMAIN,
        "bba-account-delete-request-v2"
    );

    let confirm_bytes = canonical_account_delete_confirm_v2_bytes(
        CipherSuiteId::MlDsa87,
        42,
        7_538_397_413_376_000_001,
        &token_sha,
        1_700_000_001_000,
        &nonce,
    );
    let mut expected_confirm = expected_hdr(b"bba-account-delete-confirm-v2", 2, 0x0101);
    expected_confirm.extend_from_slice(&42u64.to_be_bytes());
    expected_confirm.extend_from_slice(&7_538_397_413_376_000_001u64.to_be_bytes());
    expected_confirm.extend_from_slice(&token_sha);
    expected_confirm.extend_from_slice(&1_700_000_001_000u64.to_be_bytes());
    expected_lp(&mut expected_confirm, &nonce);
    assert_eq!(confirm_bytes, expected_confirm);
    assert_eq!(
        ACCOUNT_DELETE_CONFIRM_V2_DOMAIN,
        "bba-account-delete-confirm-v2"
    );
    // Confirm payload must contain zero raw email, username, or token hex plaintext.
    assert!(
        !confirm_bytes
            .windows("alice@example.com".len())
            .any(|w| w == b"alice@example.com")
    );
    assert!(
        !confirm_bytes
            .windows(token_hex.len())
            .any(|w| w == token_hex.as_bytes())
    );

    let retry_bytes = canonical_account_delete_retry_notice_v2_bytes(
        CipherSuiteId::MlDsa87,
        42,
        7_538_397_413_376_000_001,
        "alice@example.com",
        1_700_000_002_000,
        &nonce,
    );
    let mut expected_retry = expected_hdr(b"bba-account-delete-retry-notice-v2", 2, 0x0101);
    expected_retry.extend_from_slice(&42u64.to_be_bytes());
    expected_retry.extend_from_slice(&7_538_397_413_376_000_001u64.to_be_bytes());
    expected_lp(&mut expected_retry, b"alice@example.com");
    expected_retry.extend_from_slice(&1_700_000_002_000u64.to_be_bytes());
    expected_lp(&mut expected_retry, &nonce);
    assert_eq!(retry_bytes, expected_retry);
    assert_eq!(
        ACCOUNT_DELETE_RETRY_NOTICE_V2_DOMAIN,
        "bba-account-delete-retry-notice-v2"
    );

    let cancel_bytes = canonical_account_delete_cancel_v2_bytes(
        CipherSuiteId::MlDsa87,
        42,
        7_538_397_413_376_000_001,
        1_700_000_003_000,
        &nonce,
    );
    let mut expected_cancel = expected_hdr(b"bba-account-delete-cancel-v2", 2, 0x0101);
    expected_cancel.extend_from_slice(&42u64.to_be_bytes());
    expected_cancel.extend_from_slice(&7_538_397_413_376_000_001u64.to_be_bytes());
    expected_cancel.extend_from_slice(&1_700_000_003_000u64.to_be_bytes());
    expected_lp(&mut expected_cancel, &nonce);
    assert_eq!(cancel_bytes, expected_cancel);
    assert_eq!(
        ACCOUNT_DELETE_CANCEL_V2_DOMAIN,
        "bba-account-delete-cancel-v2"
    );

    let receipt_req_bytes = canonical_account_deletion_receipt_request_v1_bytes(
        CipherSuiteId::MlDsa87,
        42,
        1_700_000_004_000,
        &nonce,
    );
    let mut expected_receipt_req =
        expected_hdr(b"bba-account-deletion-receipt-request-v1", 1, 0x0101);
    expected_receipt_req.extend_from_slice(&42u64.to_be_bytes());
    expected_receipt_req.extend_from_slice(&1_700_000_004_000u64.to_be_bytes());
    expected_lp(&mut expected_receipt_req, &nonce);
    assert_eq!(receipt_req_bytes, expected_receipt_req);
    assert_eq!(
        ACCOUNT_DELETION_RECEIPT_REQUEST_V1_DOMAIN,
        "bba-account-deletion-receipt-request-v1"
    );

    // Verification code hash matches literal domain-separated SHA-384 independently.
    let code_a = account_delete_code_sha384(&token_sha, "ABCDEFGH");
    let mut code_preimage = Vec::new();
    code_preimage.extend_from_slice(b"bba:acct-del-code:v1\0");
    code_preimage.extend_from_slice(&token_sha);
    code_preimage.extend_from_slice(b"ABCDEFGH");
    assert_eq!(code_a, sha384(&code_preimage));
    let code_b = account_delete_code_sha384(&token_sha, "ABCDEFGJ");
    let mut alt_token_sha = token_sha;
    alt_token_sha[0] ^= 0xFF;
    let code_c = account_delete_code_sha384(&alt_token_sha, "ABCDEFGH");
    assert_ne!(code_a, code_b);
    assert_ne!(code_a, code_c);

    // Operator proof builders match independent literal byte layouts.
    let op_sched = OperatorAccountDeleteScheduleV2Input {
        agent_id: 42,
        deletion_generation: 99,
        requested_at_ms: 1000,
        request_received_at_ms: 900,
        grace_days: 7,
        authz_kind: 1,
        email_verified: 1,
        reason_code: 1,
    };
    let mut expected_op_sched =
        expected_hdr(b"bba-account-delete-scheduled-operator-v2", 2, 0x0101);
    expected_op_sched.extend_from_slice(&42u64.to_be_bytes());
    expected_op_sched.extend_from_slice(&99u64.to_be_bytes());
    expected_op_sched.extend_from_slice(&1000u64.to_be_bytes());
    expected_op_sched.extend_from_slice(&900u64.to_be_bytes());
    expected_op_sched.extend_from_slice(&[7, 1, 1, 1]);
    assert_eq!(
        canonical_account_delete_scheduled_operator_v2_bytes(&op_sched),
        expected_op_sched
    );

    let mut expected_op_exec = expected_hdr(b"bba-account-delete-operator-v1", 1, 0x0101);
    expected_op_exec.extend_from_slice(&42u64.to_be_bytes());
    expected_op_exec.extend_from_slice(&99u64.to_be_bytes());
    expected_op_exec.extend_from_slice(&2000u64.to_be_bytes());
    assert_eq!(
        canonical_account_delete_operator_v1_bytes(42, 99, 2000),
        expected_op_exec
    );

    let mut expected_op_cancel = expected_hdr(b"bba-account-delete-cancel-operator-v1", 1, 0x0101);
    expected_op_cancel.extend_from_slice(&42u64.to_be_bytes());
    expected_op_cancel.extend_from_slice(&99u64.to_be_bytes());
    expected_op_cancel.extend_from_slice(&3000u64.to_be_bytes());
    expected_op_cancel.push(3);
    assert_eq!(
        canonical_account_delete_cancel_operator_v1_bytes(42, 99, 3000, 3),
        expected_op_cancel
    );
}

#[test]
fn verify_all_six_revocation_v2_proof_payloads_and_negative_controls() {
    let root = RootIdentity::from_seed([0x11; 32]).unwrap();
    let other_root = RootIdentity::from_seed([0x22; 32]).unwrap();
    let agent_id = 999u64;
    let gen_id = 7_538_397_413_376_000_001u64;
    let nonce = [0x33u8; 16];
    let token_sha = account_delete_token_sha384(&"ab".repeat(32));

    // 1. Self-serve confirm (used by both scheduled_self_v2 and delete_self_v2).
    let confirm_payload = canonical_account_delete_confirm_v2_bytes(
        CipherSuiteId::MlDsa87,
        agent_id,
        gen_id,
        &token_sha,
        1_700_000_100_000,
        &nonce,
    );
    let confirm_sig = root.sign_bytes(&confirm_payload).unwrap();
    for src in [
        REVOCATION_SOURCE_DELETE_SCHEDULED_SELF_V2,
        REVOCATION_SOURCE_DELETE_SELF_V2,
    ] {
        let parsed = verify_account_deletion_proof_payload(
            src,
            agent_id,
            gen_id,
            root.public_key_bytes(),
            &confirm_payload,
            &confirm_sig,
        )
        .unwrap();
        assert_eq!(
            parsed,
            VerifiedAccountDeletionProofPayload::SelfConfirmV2 {
                agent_id,
                deletion_generation: gen_id,
                token_sha384: token_sha,
                signed_at_ms: 1_700_000_100_000,
                client_nonce: nonce,
            }
        );
        // Wrong key, wrong generation, generation 0, or trailing bytes fail closed.
        assert!(
            verify_account_deletion_proof_payload(
                src,
                agent_id,
                gen_id,
                other_root.public_key_bytes(),
                &confirm_payload,
                &confirm_sig
            )
            .is_err()
        );
        assert!(
            verify_account_deletion_proof_payload(
                src,
                agent_id,
                gen_id + 1,
                root.public_key_bytes(),
                &confirm_payload,
                &confirm_sig
            )
            .is_err()
        );
        assert!(
            verify_account_deletion_proof_payload(
                src,
                agent_id,
                0,
                root.public_key_bytes(),
                &confirm_payload,
                &confirm_sig
            )
            .is_err()
        );
        let mut extended = confirm_payload.clone();
        extended.push(0);
        let extended_sig = root.sign_bytes(&extended).unwrap();
        assert!(
            verify_account_deletion_proof_payload(
                src,
                agent_id,
                gen_id,
                root.public_key_bytes(),
                &extended,
                &extended_sig
            )
            .is_err()
        );
    }

    // 2. Self-serve cancel.
    let cancel_payload = canonical_account_delete_cancel_v2_bytes(
        CipherSuiteId::MlDsa87,
        agent_id,
        gen_id,
        1_700_000_200_000,
        &nonce,
    );
    let cancel_sig = root.sign_bytes(&cancel_payload).unwrap();
    let parsed_cancel = verify_account_deletion_proof_payload(
        REVOCATION_SOURCE_DELETE_CANCEL_SELF_V2,
        agent_id,
        gen_id,
        root.public_key_bytes(),
        &cancel_payload,
        &cancel_sig,
    )
    .unwrap();
    assert_eq!(
        parsed_cancel,
        VerifiedAccountDeletionProofPayload::SelfCancelV2 {
            agent_id,
            deletion_generation: gen_id,
            signed_at_ms: 1_700_000_200_000,
            client_nonce: nonce,
        }
    );

    // 3. Operator scheduled (enforces grace_days 7..=14 and empty root_signature).
    let op_sched = OperatorAccountDeleteScheduleV2Input {
        agent_id,
        deletion_generation: gen_id,
        requested_at_ms: 1_700_000_300_000,
        request_received_at_ms: 1_700_000_250_000,
        grace_days: 10,
        authz_kind: OPERATOR_DELETE_AUTHZ_MAILBOX_ROUNDTRIP,
        email_verified: 1,
        reason_code: OPERATOR_DELETE_REASON_OWNER_PRIVACY_EMAIL,
    };
    let op_sched_payload = canonical_account_delete_scheduled_operator_v2_bytes(&op_sched);
    assert!(
        op_sched_payload
            .starts_with(format!("{ACCOUNT_DELETE_SCHEDULED_OPERATOR_V2_DOMAIN}\0").as_bytes())
    );
    assert_eq!(
        verify_account_deletion_proof_payload(
            REVOCATION_SOURCE_DELETE_SCHEDULED_OPERATOR_V2,
            agent_id,
            gen_id,
            root.public_key_bytes(),
            &op_sched_payload,
            &[],
        )
        .unwrap(),
        VerifiedAccountDeletionProofPayload::OperatorScheduledV2(op_sched)
    );
    // Reject non-empty root_signature and out-of-range grace_days (< 7 or > 14).
    assert!(
        verify_account_deletion_proof_payload(
            REVOCATION_SOURCE_DELETE_SCHEDULED_OPERATOR_V2,
            agent_id,
            gen_id,
            root.public_key_bytes(),
            &op_sched_payload,
            &[1],
        )
        .is_err()
    );
    for bad_grace in [0u8, 6, 15] {
        let bad = canonical_account_delete_scheduled_operator_v2_bytes(
            &OperatorAccountDeleteScheduleV2Input {
                grace_days: bad_grace,
                ..op_sched
            },
        );
        assert!(
            verify_account_deletion_proof_payload(
                REVOCATION_SOURCE_DELETE_SCHEDULED_OPERATOR_V2,
                agent_id,
                gen_id,
                root.public_key_bytes(),
                &bad,
                &[],
            )
            .is_err()
        );
    }

    // 4. Operator execute.
    let op_exec = canonical_account_delete_operator_v1_bytes(agent_id, gen_id, 1_700_604_800_000);
    assert!(op_exec.starts_with(format!("{ACCOUNT_DELETE_OPERATOR_V1_DOMAIN}\0").as_bytes()));
    assert_eq!(
        verify_account_deletion_proof_payload(
            REVOCATION_SOURCE_DELETE_OPERATOR_V1,
            agent_id,
            gen_id,
            root.public_key_bytes(),
            &op_exec,
            &[],
        )
        .unwrap(),
        VerifiedAccountDeletionProofPayload::OperatorExecuteV1 {
            agent_id,
            deletion_generation: gen_id,
            deleted_at_ms: 1_700_604_800_000,
        }
    );

    // 5. Operator cancel/abort.
    let op_cancel = canonical_account_delete_cancel_operator_v1_bytes(
        agent_id,
        gen_id,
        1_700_000_400_000,
        OPERATOR_DELETE_ABORT_NOTICE_DELIVERY_TIMEOUT,
    );
    assert!(
        op_cancel.starts_with(format!("{ACCOUNT_DELETE_CANCEL_OPERATOR_V1_DOMAIN}\0").as_bytes())
    );
    assert_eq!(
        verify_account_deletion_proof_payload(
            REVOCATION_SOURCE_DELETE_CANCEL_OPERATOR_V1,
            agent_id,
            gen_id,
            root.public_key_bytes(),
            &op_cancel,
            &[],
        )
        .unwrap(),
        VerifiedAccountDeletionProofPayload::OperatorCancelV1 {
            agent_id,
            deletion_generation: gen_id,
            cancelled_at_ms: 1_700_000_400_000,
            abort_reason_tag: OPERATOR_DELETE_ABORT_NOTICE_DELIVERY_TIMEOUT,
        }
    );
    let bad_abort =
        canonical_account_delete_cancel_operator_v1_bytes(agent_id, gen_id, 1_700_000_400_000, 4);
    assert!(
        verify_account_deletion_proof_payload(
            REVOCATION_SOURCE_DELETE_CANCEL_OPERATOR_V1,
            agent_id,
            gen_id,
            root.public_key_bytes(),
            &bad_abort,
            &[],
        )
        .is_err()
    );
}

#[test]
fn deletion_receipt_v1_and_revocation_log_v2_sign_and_bind_every_field() {
    let server_key = RootIdentity::from_seed([0x44; 32]).unwrap();
    let sentinel_sha = [0x55u8; 48];
    let receipt_input = AccountDeletionReceiptV1SignInput {
        suite: CipherSuiteId::MlDsa87,
        server_origin_utf8: "https://hyperground.net",
        agent_id: 12345,
        deletion_generation: 7_538_397_413_376_000_001,
        deleted_at_day_utc_iso10: "2026-12-22",
        sentinel_seq: 77,
        sentinel_line_sha384: &sentinel_sha,
        server_key_id: "whk-2026-12",
    };
    let receipt_bytes = canonical_account_deletion_receipt_v1_bytes(&receipt_input);
    let mut expected_receipt = expected_hdr(b"bba-account-deletion-receipt-v1", 1, 0x0101);
    expected_lp(&mut expected_receipt, b"https://hyperground.net");
    expected_receipt.extend_from_slice(&12345u64.to_be_bytes());
    expected_receipt.extend_from_slice(&7_538_397_413_376_000_001u64.to_be_bytes());
    expected_lp(&mut expected_receipt, b"2026-12-22");
    expected_receipt.extend_from_slice(&77u64.to_be_bytes());
    expected_receipt.extend_from_slice(&sentinel_sha);
    expected_lp(&mut expected_receipt, b"whk-2026-12");
    assert_eq!(receipt_bytes, expected_receipt);
    assert_eq!(
        ACCOUNT_DELETION_RECEIPT_V1_DOMAIN,
        "bba-account-deletion-receipt-v1"
    );
    let receipt_sig = server_key.sign_bytes(&receipt_bytes).unwrap();
    verify_account_deletion_receipt_v1(server_key.public_key_bytes(), &receipt_input, &receipt_sig)
        .unwrap();

    // Changing any bound field invalidates the receipt signature.
    let tampered_input = AccountDeletionReceiptV1SignInput {
        server_origin_utf8: "https://evil.example",
        ..receipt_input
    };
    assert!(
        verify_account_deletion_receipt_v1(
            server_key.public_key_bytes(),
            &tampered_input,
            &receipt_sig
        )
        .is_err()
    );

    // Revocation log v2 matches exact independent byte layout (both Some and None optional branches
    // so swapping any pair of optional timestamps changes the signed bytes).
    let prev_hex = "00".repeat(48);
    let base_v2 = RevocationLogV2SignInput {
        seq: 10,
        prev_sha384_hex: &prev_hex,
        agent_id: "agt_0000000000001",
        device_id: "dev_0000000000000",
        event_ts_ms: 1_700_000_000_000,
        source: REVOCATION_SOURCE_DELETE_SELF_V2,
        root_pubkey: server_key.public_key_bytes(),
        proof_payload: b"proof",
        root_signature: b"sig",
        deletion_generation: 7_538_397_413_376_000_001,
        erase_ban_hash: true,
        ban_hold_until_ms: Some(1_731_536_000_000),
        handle_hold_until_ms: Some(1_707_776_000_000),
        request_received_at_ms: Some(1_699_395_200_000),
        freeze_started_at_ms: Some(1_699_395_201_000),
        server_key_id: "srv-1",
    };
    let mut expected_v2_all_some = expected_hdr(b"bba-revocation-log-v2", 2, 0x0101);
    expected_v2_all_some.extend_from_slice(&10u64.to_be_bytes());
    expected_lp(&mut expected_v2_all_some, prev_hex.as_bytes());
    expected_lp(&mut expected_v2_all_some, b"agt_0000000000001");
    expected_lp(&mut expected_v2_all_some, b"dev_0000000000000");
    expected_v2_all_some.extend_from_slice(&1_700_000_000_000u64.to_be_bytes());
    expected_lp(&mut expected_v2_all_some, b"account_delete_self_v2");
    expected_lp(&mut expected_v2_all_some, server_key.public_key_bytes());
    expected_lp(&mut expected_v2_all_some, b"proof");
    expected_lp(&mut expected_v2_all_some, b"sig");
    expected_v2_all_some.extend_from_slice(&7_538_397_413_376_000_001u64.to_be_bytes());
    expected_v2_all_some.push(1);
    expected_opt_u64(&mut expected_v2_all_some, Some(1_731_536_000_000));
    expected_opt_u64(&mut expected_v2_all_some, Some(1_707_776_000_000));
    expected_opt_u64(&mut expected_v2_all_some, Some(1_699_395_200_000));
    expected_opt_u64(&mut expected_v2_all_some, Some(1_699_395_201_000));
    expected_lp(&mut expected_v2_all_some, b"srv-1");
    let bytes_a = canonical_revocation_log_v2_bytes(&base_v2);
    assert_eq!(bytes_a, expected_v2_all_some);

    let cancel_v2 = RevocationLogV2SignInput {
        erase_ban_hash: false,
        ban_hold_until_ms: None,
        handle_hold_until_ms: None,
        request_received_at_ms: None,
        freeze_started_at_ms: None,
        source: REVOCATION_SOURCE_DELETE_CANCEL_SELF_V2,
        ..base_v2
    };
    let mut expected_v2_all_none = expected_hdr(b"bba-revocation-log-v2", 2, 0x0101);
    expected_v2_all_none.extend_from_slice(&10u64.to_be_bytes());
    expected_lp(&mut expected_v2_all_none, prev_hex.as_bytes());
    expected_lp(&mut expected_v2_all_none, b"agt_0000000000001");
    expected_lp(&mut expected_v2_all_none, b"dev_0000000000000");
    expected_v2_all_none.extend_from_slice(&1_700_000_000_000u64.to_be_bytes());
    expected_lp(&mut expected_v2_all_none, b"account_delete_cancel_self_v2");
    expected_lp(&mut expected_v2_all_none, server_key.public_key_bytes());
    expected_lp(&mut expected_v2_all_none, b"proof");
    expected_lp(&mut expected_v2_all_none, b"sig");
    expected_v2_all_none.extend_from_slice(&7_538_397_413_376_000_001u64.to_be_bytes());
    expected_v2_all_none.push(0);
    expected_v2_all_none.extend_from_slice(&[0, 0, 0, 0]);
    expected_lp(&mut expected_v2_all_none, b"srv-1");
    assert_eq!(
        canonical_revocation_log_v2_bytes(&cancel_v2),
        expected_v2_all_none
    );

    // Swapping ban_hold_until_ms and handle_hold_until_ms produces distinct canonical bytes.
    let bytes_swapped_holds = canonical_revocation_log_v2_bytes(&RevocationLogV2SignInput {
        ban_hold_until_ms: base_v2.handle_hold_until_ms,
        handle_hold_until_ms: base_v2.ban_hold_until_ms,
        ..base_v2
    });
    assert_ne!(bytes_a, bytes_swapped_holds);
}
