//! Contract (docs/agent-docs-site-spec.md §8.6): every committed signing vector in
//! `open/docs-site/fixtures/signing/` rebuilds byte-exact from its fields with the `bba-crypto`
//! canonical builders, its public key derives from the published test seed, and its committed
//! ML-DSA-87 signature verifies (and stops verifying once the message is altered). Fails when a
//! canonical layout changes without `npm run generate` in `open/docs-site`.

use std::path::PathBuf;

#[test]
fn committed_signing_vectors_verify_and_match_canonical_bytes() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs-site/fixtures/signing");
    match bba_docgen::vectors::check(&dir) {
        Ok(verified) => assert!(
            verified
                >= bba_docgen::vectors::definitions()
                    .map(|d| d.iter().map(|l| l.cases.len()).sum::<usize>())
                    .unwrap_or(usize::MAX),
            "only {verified} signatures verified"
        ),
        Err(problems) => panic!(
            "{} signing-vector problem(s):\n  {}",
            problems.len(),
            problems.join("\n  ")
        ),
    }
}
