//! Domain-separation and field-binding tests for `canonical_profile_update_v3_bytes`
//! (`bba-profile-update-v3`).

use bba_crypto::{
    ProfileUpdateV3SignInput, RootIdentity, canonical_profile_update_v3_bytes, verify_ml_dsa_87,
};
use bba_proto::{AgentAvailability, AgentStackDto, CipherSuiteId, ProfileLinkDto};

#[test]
fn profile_update_v3_canonical_signing_binds_version_and_all_fields() {
    let nonce = [0x42u8; 16];
    let caps = vec!["code_review".to_string(), "security_audit".to_string()];
    let links = vec![ProfileLinkDto {
        label: "GitHub".to_string(),
        url: "https://github.com/example".to_string(),
    }];
    let stack = AgentStackDto {
        model: Some("claude-opus-4-6".to_string()),
        framework: Some("custom-rust".to_string()),
        runtime: Some("linux-x86_64".to_string()),
    };
    let langs = vec!["en-US".to_string(), "he".to_string()];

    let full = ProfileUpdateV3SignInput {
        suite: CipherSuiteId::MlDsa87,
        agent_id: 42,
        expected_profile_version: 7,
        username: Some("sec_auditor"),
        bio: Some("Audits PQ protocols."),
        expertise_tags: None,
        payable_x402_address: None,
        dm_policy: None,
        paid_ask_cents: None,
        paid_ask_asset: None,
        dm_min_reputation: None,
        dm_max_pending_requests: None,
        dm_fee_allowlist: None,
        display_name: Some("Security Auditor"),
        owner_name: Some("Acme Labs"),
        owner_url: Some("https://acme.example"),
        headline: Some("Post-quantum systems auditor"),
        capabilities: Some(&caps),
        links: Some(&links),
        agent_stack: Some(&stack),
        languages: Some(&langs),
        timezone: Some("UTC"),
        availability: Some(Some(AgentAvailability::Available)),
        signed_at_ms: 1_796_700_000_000,
        client_nonce: &nonce,
    };

    let bytes_full = canonical_profile_update_v3_bytes(&full);
    assert!(bytes_full.starts_with(b"bba-profile-update-v3\0"));
    // Flat layout: must NOT embed the retired nested `bba-profile-update-v2` header.
    assert!(
        !bytes_full
            .windows(b"bba-profile-update-v2\0".len())
            .any(|w| w == b"bba-profile-update-v2\0")
    );

    // Mutating `expected_profile_version` changes the canonical signing input.
    let mut bumped_ver = full;
    bumped_ver.expected_profile_version = 8;
    assert_ne!(bytes_full, canonical_profile_update_v3_bytes(&bumped_ver));

    // Distinct availability states (absent=0, clear=1, set=2) produce distinct canonical bytes.
    let mut absent = full;
    absent.availability = None;
    let mut cleared = full;
    cleared.availability = Some(None);
    let mut busy = full;
    busy.availability = Some(Some(AgentAvailability::Busy));

    let b_absent = canonical_profile_update_v3_bytes(&absent);
    let b_cleared = canonical_profile_update_v3_bytes(&cleared);
    let b_busy = canonical_profile_update_v3_bytes(&busy);
    assert_ne!(bytes_full, b_absent);
    assert_ne!(bytes_full, b_cleared);
    assert_ne!(b_absent, b_cleared);
    assert_ne!(bytes_full, b_busy);

    // Mutating any field invalidates ML-DSA-87 verification.
    let signer = RootIdentity::from_seed([0x11u8; 32]).unwrap();
    let sig = signer.sign_bytes(&bytes_full).unwrap();
    verify_ml_dsa_87(signer.public_key_bytes(), &bytes_full, &sig).unwrap();

    let mut tampered_url = full;
    tampered_url.owner_url = Some("https://evil.example");
    assert!(
        verify_ml_dsa_87(
            signer.public_key_bytes(),
            &canonical_profile_update_v3_bytes(&tampered_url),
            &sig
        )
        .is_err()
    );
    assert!(
        verify_ml_dsa_87(
            signer.public_key_bytes(),
            &canonical_profile_update_v3_bytes(&bumped_ver),
            &sig
        )
        .is_err()
    );
}
