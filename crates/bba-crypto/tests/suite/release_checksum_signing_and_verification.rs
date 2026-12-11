use bba_crypto::{
    ML_DSA_87_PUBLIC_KEY_BYTES, ML_DSA_87_SIGNATURE_BYTES, ReleaseVerifyError, RootIdentity,
    canonical_release_checksums_v1_bytes, parse_release_signature_bytes,
    parse_release_signing_pubkey, parse_sha384sums, sha384_file_hex, sign_release_checksums_v1,
    verify_file_sha384, verify_release_checksums_v1,
};
use bba_proto::b64_encode;
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_dir(tag: &str) -> std::io::Result<std::path::PathBuf> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("bba-rel-{tag}-{}-{nanos}", std::process::id()));
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

#[test]
fn release_checksum_signing_and_verification_roundtrip_and_tamper_matrix() {
    let dir = temp_dir("roundtrip").expect("create temp dir");
    let tarball_path = dir.join("bba-v1.0.0-aarch64-apple-darwin.tar.gz");
    let skill_path = dir.join("SKILL.md");
    fs::write(&tarball_path, b"deterministic-release-tarball-payload").expect("write tarball");
    fs::write(&skill_path, b"# BBA Agent Guide\n").expect("write skill");

    let tarball_hex = sha384_file_hex(&tarball_path).expect("hash tarball");
    let skill_hex = sha384_file_hex(&skill_path).expect("hash skill");
    assert_eq!(tarball_hex.len(), 96);
    assert_eq!(skill_hex.len(), 96);

    let sums_text =
        format!("{skill_hex}  SKILL.md\n{tarball_hex}  bba-v1.0.0-aarch64-apple-darwin.tar.gz\n");
    let entries = parse_sha384sums(sums_text.as_bytes()).expect("parse valid SHA384SUMS");
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].filename, "SKILL.md");
    assert_eq!(
        entries[1].filename,
        "bba-v1.0.0-aarch64-apple-darwin.tar.gz"
    );

    let release_key = RootIdentity::generate().expect("generate release key");
    let sig = sign_release_checksums_v1(&release_key, "v1.0.0", sums_text.as_bytes())
        .expect("sign SHA384SUMS");
    assert_eq!(sig.len(), ML_DSA_87_SIGNATURE_BYTES);

    // Valid signature + exact version tag + exact SHA384SUMS bytes pass.
    verify_release_checksums_v1(
        release_key.public_key_bytes(),
        "v1.0.0",
        sums_text.as_bytes(),
        &sig,
    )
    .expect("verify valid release signature");

    // Both raw and PEM/commented base64 key & signature encodings round-trip identically.
    let pem_like_pubkey = format!(
        "# BBA release ML-DSA-87 public key\n-----BEGIN BBA RELEASE ML-DSA-87 PUBLIC KEY-----\n{}\n-----END BBA RELEASE ML-DSA-87 PUBLIC KEY-----\n",
        b64_encode(release_key.public_key_bytes())
    );
    let parsed_pk =
        parse_release_signing_pubkey(pem_like_pubkey.as_bytes()).expect("parse PEM/b64 pubkey");
    assert_eq!(parsed_pk.len(), ML_DSA_87_PUBLIC_KEY_BYTES);
    assert_eq!(parsed_pk.as_slice(), release_key.public_key_bytes());
    assert_eq!(
        parse_release_signing_pubkey(release_key.public_key_bytes()).expect("parse raw pubkey"),
        release_key.public_key_bytes()
    );

    let b64_sig = format!("{}\n", b64_encode(&sig));
    assert_eq!(
        parse_release_signature_bytes(b64_sig.as_bytes()).expect("parse b64 sig"),
        sig
    );
    assert_eq!(
        parse_release_signature_bytes(&sig).expect("parse raw sig"),
        sig
    );

    // Version tag substitution MUST fail closed.
    let wrong_ver = verify_release_checksums_v1(
        release_key.public_key_bytes(),
        "v1.0.1",
        sums_text.as_bytes(),
        &sig,
    );
    assert!(matches!(
        wrong_ver,
        Err(ReleaseVerifyError::InvalidSignature)
    ));

    // 1-byte SHA384SUMS tamper MUST fail closed.
    let mut tampered_sums = sums_text.as_bytes().to_vec();
    tampered_sums[0] ^= 0x01;
    let wrong_sums = verify_release_checksums_v1(
        release_key.public_key_bytes(),
        "v1.0.0",
        &tampered_sums,
        &sig,
    );
    assert!(matches!(
        wrong_sums,
        Err(ReleaseVerifyError::InvalidSignature)
    ));

    // Wrong release public key MUST fail closed.
    let attacker_key = RootIdentity::generate().expect("generate attacker key");
    let wrong_key = verify_release_checksums_v1(
        attacker_key.public_key_bytes(),
        "v1.0.0",
        sums_text.as_bytes(),
        &sig,
    );
    assert!(matches!(
        wrong_key,
        Err(ReleaseVerifyError::InvalidSignature)
    ));

    // Canonical bytes bind domain header, version tag, and exact SHA384SUMS bytes.
    let msg_a = canonical_release_checksums_v1_bytes("v1.0.0", sums_text.as_bytes());
    let msg_b = canonical_release_checksums_v1_bytes("v1.0.1", sums_text.as_bytes());
    assert!(msg_a.starts_with(b"bba-release-checksums-v1\0"));
    assert_ne!(msg_a, msg_b);

    // Artifact SHA-384 verification catches 1-byte tamper.
    verify_file_sha384(&tarball_path, &entries[1].filename, &entries[1].sha384_hex)
        .expect("untampered tarball passes");
    fs::write(&tarball_path, b"deterministic-release-tarball-payloae").expect("tamper 1 byte");
    let tamper_err =
        verify_file_sha384(&tarball_path, &entries[1].filename, &entries[1].sha384_hex);
    assert!(matches!(
        tamper_err,
        Err(ReleaseVerifyError::HashMismatch { .. })
    ));

    // Unsafe SHA384SUMS entries (path traversal, duplicate names, CRLF, uppercase) fail closed.
    assert!(parse_sha384sums(format!("{tarball_hex}  ../evil.tar.gz\n").as_bytes()).is_err());
    assert!(parse_sha384sums(format!("{tarball_hex}  sub/evil.tar.gz\n").as_bytes()).is_err());
    assert!(parse_sha384sums(format!("{tarball_hex}  SKILL.md\r\n").as_bytes()).is_err());
    assert!(
        parse_sha384sums(format!("{}  SKILL.md\n", tarball_hex.to_ascii_uppercase()).as_bytes())
            .is_err()
    );
    assert!(
        parse_sha384sums(format!("{tarball_hex}  SKILL.md\n{skill_hex}  SKILL.md\n").as_bytes())
            .is_err()
    );

    // Embedded open/RELEASE_SIGNING_KEY.pub MUST parse as a valid 2,592-byte ML-DSA-87 public key.
    let embedded = include_bytes!("../../../../RELEASE_SIGNING_KEY.pub");
    let embedded_pk = parse_release_signing_pubkey(embedded)
        .expect("embedded open/RELEASE_SIGNING_KEY.pub must decode to a valid ML-DSA-87 key");
    assert_eq!(embedded_pk.len(), ML_DSA_87_PUBLIC_KEY_BYTES);

    let _ = fs::remove_dir_all(&dir);
}
