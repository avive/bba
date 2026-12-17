//! Domain-separated in-memory Argon2id key cache for `~/.hgy/inbox-filtered-recovery.enc`
//! (`aad = b"bba-inbox-filtered-recovery-v1"`).
//!
//! Preserves the exact unchanged [`SealedKeystore`] wire format and interoperates bidirectionally
//! with uncached [`seal_inbox_recovery`] / [`open_inbox_recovery`], while eliminating redundant
//! 64 MiB Argon2id derivations across consecutive open/save/drain operations within one CLI
//! invocation or `hgy watch` session.

use crate::{
    CryptoError, SealedKeystore, aes256_gcm_open, aes256_gcm_seal, derive_passphrase_key_into,
    open_passphrase_blob, random_bytes, seal_passphrase_blob,
};
use aws_lc_rs::hmac;
use bba_proto::CipherSuiteId;
use zeroize::{Zeroize as _, Zeroizing};

/// Domain-separated AEAD Associated Data for `~/.hgy/inbox-filtered-recovery.enc`.
const INBOX_RECOVERY_AAD: &[u8] = b"bba-inbox-filtered-recovery-v1";
/// Domain separator for per-cache HMAC-SHA-384 passphrase binding.
const PASS_HMAC_DOMAIN: &[u8] = b"bba-inbox-recovery-pass-digest-v1\0";

/// Maximum consecutive writes while one [`InboxRecoveryKeyCache`] instance continuously retains a
/// single Argon2id salt before rotating to a fresh random 16-byte salt.
///
/// Every write always generates a fresh CSPRNG 12-byte AES-256-GCM nonce. Cold opens count the
/// existing on-disk ciphertext as invocation 1, and warm opens do not reset the counter. Note that
/// this bound is enforced per cache instance while it retains one salt (clearing/replacing the
/// cache or adopting a salt rotated by another process restarts that cache instance's counter at
/// 1; random 96-bit GCM nonces remain safe well up to NIST SP 800-38D's `2^32` invocation limit).
pub const MAX_CACHED_RECOVERY_WRITES_PER_SALT: u32 = 256;

/// Domain-separated in-memory Argon2id key cache for `inbox-filtered-recovery.enc` (`aad =
/// b"bba-inbox-filtered-recovery-v1"`).
///
/// Avoids redundant 64 MiB Argon2id derivations across consecutive open/save calls within one CLI
/// invocation or `hgy watch` session while preserving the exact [`SealedKeystore`] wire format,
/// fresh random 12-byte GCM nonces on every write, per-cache keyed constant-time HMAC-SHA-384
/// passphrase binding (preventing offline SHA-speed passphrase guessing from a leaked digest
/// fragment), periodic salt rotation, and zeroization on [`Self::clear`] and [`Drop`].
pub struct InboxRecoveryKeyCache {
    salt: Option<[u8; 16]>,
    hmac_key: Zeroizing<[u8; 32]>,
    hmac_key_initialized: bool,
    pass_digest: Zeroizing<[u8; 48]>,
    key: Zeroizing<[u8; 32]>,
    writes_with_salt: u32,
    kdf_derivations: u64,
}

impl Default for InboxRecoveryKeyCache {
    fn default() -> Self {
        Self {
            salt: None,
            hmac_key: Zeroizing::new([0u8; 32]),
            hmac_key_initialized: false,
            pass_digest: Zeroizing::new([0u8; 48]),
            key: Zeroizing::new([0u8; 32]),
            writes_with_salt: 0,
            kdf_derivations: 0,
        }
    }
}

impl std::fmt::Debug for InboxRecoveryKeyCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InboxRecoveryKeyCache")
            .field("warm", &self.salt.is_some())
            .field("writes_with_salt", &self.writes_with_salt)
            .field("kdf_derivations", &self.kdf_derivations)
            .finish()
    }
}

impl InboxRecoveryKeyCache {
    /// Return how many writes have reused the currently cached salt in this cache instance (for
    /// tests and diagnostics).
    #[must_use]
    pub fn writes_with_current_salt(&self) -> u32 {
        self.writes_with_salt
    }

    /// Return the currently cached 16-byte salt, if warm.
    #[must_use]
    pub fn cached_salt(&self) -> Option<[u8; 16]> {
        self.salt
    }

    /// Return total Argon2id derivations performed through this cache instance.
    #[must_use]
    pub fn kdf_derivations(&self) -> u64 {
        self.kdf_derivations
    }

    /// Explicitly wipe cached key material, per-cache HMAC key, passphrase digest, salt, and
    /// write counter in memory.
    pub fn clear(&mut self) {
        self.salt = None;
        self.hmac_key.zeroize();
        self.hmac_key_initialized = false;
        self.pass_digest.zeroize();
        self.key.zeroize();
        self.writes_with_salt = 0;
    }

    fn ensure_hmac_key(&mut self) -> Result<(), CryptoError> {
        if !self.hmac_key_initialized {
            getrandom::fill(&mut *self.hmac_key).map_err(|_| CryptoError::Rng)?;
            self.hmac_key_initialized = true;
        }
        Ok(())
    }
}

impl Drop for InboxRecoveryKeyCache {
    fn drop(&mut self) {
        self.clear();
    }
}

fn compute_pass_hmac_into(hmac_key: &[u8; 32], passphrase: &[u8], out: &mut [u8; 48]) {
    let key = hmac::Key::new(hmac::HMAC_SHA384, hmac_key);
    let mut ctx = hmac::Context::with_key(&key);
    ctx.update(PASS_HMAC_DOMAIN);
    ctx.update(passphrase);
    let tag = ctx.sign();
    out.copy_from_slice(tag.as_ref());
}

fn pass_digest_ct_eq(a: &[u8; 48], b: &[u8; 48]) -> bool {
    aws_lc_rs::constant_time::verify_slices_are_equal(a, b).is_ok()
}

/// Seal a local `~/.hgy/inbox-filtered-recovery.enc` payload at rest using Argon2id + AES-256-GCM
/// pinned strictly to domain `aad = b"bba-inbox-filtered-recovery-v1"` so keystore, MLS-state,
/// and inbox-recovery ciphertexts cannot be substituted for one another.
pub fn seal_inbox_recovery(
    passphrase: &[u8],
    secret_payload: &[u8],
) -> Result<SealedKeystore, CryptoError> {
    seal_passphrase_blob(passphrase, INBOX_RECOVERY_AAD, secret_payload)
}

/// Seal `~/.hgy/inbox-filtered-recovery.enc` reusing an optional warm [`InboxRecoveryKeyCache`]
/// (always generating a fresh CSPRNG 12-byte AES-256-GCM nonce and rotating to a fresh 16-byte
/// random salt after 256 consecutive writes under one retained salt or whenever the passphrase
/// changes).
pub fn seal_inbox_recovery_cached(
    passphrase: &[u8],
    secret_payload: &[u8],
    cache: Option<&mut InboxRecoveryKeyCache>,
) -> Result<SealedKeystore, CryptoError> {
    seal_domain_cached(INBOX_RECOVERY_AAD, passphrase, secret_payload, cache)
}

/// Seal `secret_payload` under domain `aad` with Argon2id + AES-256-GCM, reusing an optional warm
/// [`InboxRecoveryKeyCache`] (always a fresh CSPRNG 12-byte nonce; a fresh 16-byte random salt after
/// 256 writes under one retained salt or whenever the passphrase changes). One cache serves one
/// domain.
fn seal_domain_cached(
    aad: &[u8],
    passphrase: &[u8],
    secret_payload: &[u8],
    cache: Option<&mut InboxRecoveryKeyCache>,
) -> Result<SealedKeystore, CryptoError> {
    if passphrase.is_empty() || passphrase.iter().all(|b| b.is_ascii_whitespace()) {
        return Err(CryptoError::EmptyPassphrase);
    }
    let Some(c) = cache else {
        return seal_passphrase_blob(passphrase, aad, secret_payload);
    };
    if let Some(salt) = c.salt
        && c.hmac_key_initialized
        && c.writes_with_salt < MAX_CACHED_RECOVERY_WRITES_PER_SALT
    {
        let mut candidate_digest = Zeroizing::new([0u8; 48]);
        compute_pass_hmac_into(&c.hmac_key, passphrase, &mut candidate_digest);
        if pass_digest_ct_eq(&c.pass_digest, &candidate_digest) {
            let (nonce, ciphertext) = aes256_gcm_seal(&c.key, aad, secret_payload)?;
            c.writes_with_salt = c.writes_with_salt.saturating_add(1);
            return Ok(SealedKeystore {
                suite: CipherSuiteId::KeystoreArgon2idAes256Gcm,
                salt,
                nonce,
                ciphertext,
            });
        }
    }
    let salt = random_bytes::<16>()?;
    let mut derived_key = Zeroizing::new([0u8; 32]);
    derive_passphrase_key_into(passphrase, &salt, &mut derived_key)?;
    c.kdf_derivations = c.kdf_derivations.saturating_add(1);
    let (nonce, ciphertext) = aes256_gcm_seal(&derived_key, aad, secret_payload)?;
    c.ensure_hmac_key()?;
    compute_pass_hmac_into(&c.hmac_key, passphrase, &mut c.pass_digest);
    c.key.copy_from_slice(&*derived_key);
    c.salt = Some(salt);
    c.writes_with_salt = 1;
    Ok(SealedKeystore {
        suite: CipherSuiteId::KeystoreArgon2idAes256Gcm,
        salt,
        nonce,
        ciphertext,
    })
}

/// Open an Argon2id + AES-256-GCM sealed local inbox filtered-recovery store
/// (`aad = b"bba-inbox-filtered-recovery-v1"`).
pub fn open_inbox_recovery(
    passphrase: &[u8],
    sealed: &SealedKeystore,
) -> Result<Vec<u8>, CryptoError> {
    open_passphrase_blob(passphrase, INBOX_RECOVERY_AAD, sealed)
}

/// Open `~/.hgy/inbox-filtered-recovery.enc` using an optional [`InboxRecoveryKeyCache`] (skipping
/// Argon2id when `(passphrase_hmac, sealed.salt)` matches the cache and populating the cache in
/// place strictly after AEAD verification succeeds so failed opens never poison a warm entry).
pub fn open_inbox_recovery_cached(
    passphrase: &[u8],
    sealed: &SealedKeystore,
    cache: Option<&mut InboxRecoveryKeyCache>,
) -> Result<Vec<u8>, CryptoError> {
    open_domain_cached(INBOX_RECOVERY_AAD, passphrase, sealed, cache)
}

/// Open a blob sealed under domain `aad`, using an optional [`InboxRecoveryKeyCache`] (skipping
/// Argon2id when `(passphrase_hmac, sealed.salt)` matches the cache, and filling the cache only after
/// the AEAD check passes).
fn open_domain_cached(
    aad: &[u8],
    passphrase: &[u8],
    sealed: &SealedKeystore,
    cache: Option<&mut InboxRecoveryKeyCache>,
) -> Result<Vec<u8>, CryptoError> {
    if passphrase.is_empty() || passphrase.iter().all(|b| b.is_ascii_whitespace()) {
        return Err(CryptoError::EmptyPassphrase);
    }
    if sealed.suite != CipherSuiteId::KeystoreArgon2idAes256Gcm {
        return Err(CryptoError::UnsupportedSuite(sealed.suite));
    }
    let Some(c) = cache else {
        return open_passphrase_blob(passphrase, aad, sealed);
    };
    if c.salt == Some(sealed.salt) && c.hmac_key_initialized {
        let mut candidate_digest = Zeroizing::new([0u8; 48]);
        compute_pass_hmac_into(&c.hmac_key, passphrase, &mut candidate_digest);
        if pass_digest_ct_eq(&c.pass_digest, &candidate_digest) {
            return aes256_gcm_open(&c.key, &sealed.nonce, aad, &sealed.ciphertext);
        }
    }
    let mut derived_key = Zeroizing::new([0u8; 32]);
    derive_passphrase_key_into(passphrase, &sealed.salt, &mut derived_key)?;
    c.kdf_derivations = c.kdf_derivations.saturating_add(1);
    let plain = aes256_gcm_open(&derived_key, &sealed.nonce, aad, &sealed.ciphertext)?;
    c.ensure_hmac_key()?;
    compute_pass_hmac_into(&c.hmac_key, passphrase, &mut c.pass_digest);
    c.key.copy_from_slice(&*derived_key);
    c.salt = Some(sealed.salt);
    // Count the existing on-disk ciphertext as invocation 1 under this adopted salt.
    c.writes_with_salt = 1;
    Ok(plain)
}

/// Domain of the local sealed copy a `hgy watch` dead-letter row keeps of a decrypted MLS message.
const WATCH_DLQ_COPY_AAD: &[u8] = b"bba-watch-dlq-mls-v1";

/// Seal the copy a `hgy watch` dead-letter row keeps of a decrypted MLS message (Argon2id +
/// AES-256-GCM, domain `bba-watch-dlq-mls-v1`, its own salt and a fresh random nonce per blob).
/// Use a cache for this domain only.
pub fn seal_watch_dlq_copy_cached(
    passphrase: &[u8],
    secret_payload: &[u8],
    cache: Option<&mut InboxRecoveryKeyCache>,
) -> Result<SealedKeystore, CryptoError> {
    seal_domain_cached(WATCH_DLQ_COPY_AAD, passphrase, secret_payload, cache)
}

/// Open a copy sealed by [`seal_watch_dlq_copy_cached`].
pub fn open_watch_dlq_copy_cached(
    passphrase: &[u8],
    sealed: &SealedKeystore,
    cache: Option<&mut InboxRecoveryKeyCache>,
) -> Result<Vec<u8>, CryptoError> {
    open_domain_cached(WATCH_DLQ_COPY_AAD, passphrase, sealed, cache)
}
