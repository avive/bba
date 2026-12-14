//! Standard Post-Quantum TLS 1.3 transport configuration built on `rustls` + `aws-lc-rs`.
//!
//! Enforces BBA's strict transport security invariants across `hgy`, `bba-server`'s outbound
//! connectors, and `bba-server`'s native inbound TLS 1.3 listener:
//! - Strictly **TLS 1.3 only** (TLS 1.2 is compiled out and excluded from protocol versions).
//! - Strictly **AES-256-GCM (`TLS13_AES_256_GCM_SHA384`)** for both strict PQ profiles
//!   (`StrictHybridPq`, `StrictPureMlKem1024`), with `TLS13_CHACHA20_POLY1305_SHA256` additionally
//!   allowed on `PreferPqTls13`; 128-bit ciphers are always excluded.
//! - Post-quantum key exchange via **`X25519MLKEM768`** (hybrid default) or **`MLKEM1024`**
//!   (CNSA 2.0 Level 5), with an explicit `PreferPqTls13` profile used by outbound connectors
//!   (offering PQ groups first in `ClientHello`) and available as an explicit inbound opt-in on
//!   `bba-server` (where `rustls` selects the first mutually supported group in the client's
//!   `supported_groups` order). `hgy` enforces strict PQ-only and refuses `PreferPqTls13`.

use crate::CryptoError;
use rustls::crypto::CryptoProvider;
use rustls::crypto::aws_lc_rs::{self, cipher_suite, kx_group};
use rustls::{ClientConfig, RootCertStore, ServerConfig};
use rustls_pki_types::pem::PemObject as _;
use rustls_pki_types::{CertificateDer, PrivateKeyDer};
use std::io::Read as _;
use std::path::Path;
use std::sync::Arc;

/// Maximum allowed byte length for an operator-supplied custom TLS root CA PEM bundle.
pub const MAX_TLS_CA_PEM_BYTES: u64 = 64 * 1024;

/// Post-quantum TLS 1.3 key-exchange enforcement profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PqTlsProfile {
    /// Strict PQ-only hybrid default (`X25519MLKEM768` + `MLKEM1024`): refuses classical-only servers.
    #[default]
    StrictHybridPq,
    /// Strict CNSA 2.0 Level-5 pure PQ (`MLKEM1024` only + 256-bit AEAD).
    StrictPureMlKem1024,
    /// Enables PQ (`X25519MLKEM768`, `MLKEM1024`) alongside TLS 1.3 classical ECDHE (`X25519`,
    /// `SECP384R1`) and 256-bit AEAD (`TLS13_AES_256_GCM_SHA384`, `TLS13_CHACHA20_POLY1305_SHA256`),
    /// while refusing TLS 1.2 and 128-bit ciphers.
    ///
    /// Outbound clients advertise PQ groups first in `ClientHello`; on an inbound `rustls` server
    /// listener (`bba-server --tls-profile prefer-pq`), `rustls` follows the client's
    /// `supported_groups` preference order among these four groups. `hgy` refuses this profile.
    PreferPqTls13,
}

impl PqTlsProfile {
    /// Parse profile from CLI/environment value (`hybrid`, `strict-pq`, `mlkem1024`, `prefer-pq`).
    pub fn parse_str(raw: &str) -> Result<Self, CryptoError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "" | "hybrid" | "strict-pq" | "strict_pq" | "strict-hybrid-pq" | "strict_hybrid_pq"
            | "x25519mlkem768" => Ok(Self::StrictHybridPq),
            "mlkem1024"
            | "pure-pq"
            | "pure_pq"
            | "strict-pure-mlkem1024"
            | "strict_pure_mlkem1024"
            | "cnsa2" => Ok(Self::StrictPureMlKem1024),
            "prefer-pq" | "prefer_pq" | "prefer-pq-tls13" | "prefer_pq_tls13" => {
                Ok(Self::PreferPqTls13)
            }
            other => Err(CryptoError::Tls(format!(
                "unknown BBA TLS profile `{other}` (expected hybrid|mlkem1024|prefer-pq)"
            ))),
        }
    }
}

/// Build an `aws-lc-rs` `CryptoProvider` restricted strictly to approved TLS 1.3 cipher suites
/// (`TLS13_AES_256_GCM_SHA384` only for strict PQ profiles; 256-bit AEAD for `PreferPqTls13`)
/// and the selected post-quantum key-exchange profile.
pub fn build_pq_crypto_provider(profile: PqTlsProfile) -> CryptoProvider {
    let mut provider = aws_lc_rs::default_provider();
    provider.cipher_suites = match profile {
        PqTlsProfile::StrictHybridPq | PqTlsProfile::StrictPureMlKem1024 => {
            vec![cipher_suite::TLS13_AES_256_GCM_SHA384]
        }
        PqTlsProfile::PreferPqTls13 => vec![
            cipher_suite::TLS13_AES_256_GCM_SHA384,
            cipher_suite::TLS13_CHACHA20_POLY1305_SHA256,
        ],
    };
    provider.kx_groups = match profile {
        PqTlsProfile::StrictHybridPq => vec![kx_group::X25519MLKEM768, kx_group::MLKEM1024],
        PqTlsProfile::StrictPureMlKem1024 => vec![kx_group::MLKEM1024],
        PqTlsProfile::PreferPqTls13 => vec![
            kx_group::X25519MLKEM768,
            kx_group::MLKEM1024,
            kx_group::X25519,
            kx_group::SECP384R1,
        ],
    };
    provider
}

/// Build a `rustls::ClientConfig` enforcing TLS 1.3 only, 256-bit AEAD only, and `profile`
/// key exchange, rooted in Mozilla's `webpki-roots` bundle plus optional extra PEM root CAs.
pub fn build_pq_tls_client_config(
    profile: PqTlsProfile,
    extra_root_pem: Option<&[u8]>,
) -> Result<ClientConfig, CryptoError> {
    let provider = Arc::new(build_pq_crypto_provider(profile));
    let mut roots = RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());

    if let Some(pem) = extra_root_pem {
        let mut added = 0usize;
        for item in CertificateDer::pem_slice_iter(pem) {
            let cert = item.map_err(|e| CryptoError::Tls(format!("invalid root CA PEM: {e}")))?;
            roots
                .add(cert)
                .map_err(|e| CryptoError::Tls(format!("add custom root CA: {e}")))?;
            added += 1;
        }
        if added == 0 {
            return Err(CryptoError::Tls(
                "custom root CA PEM contained zero X.509 certificates".into(),
            ));
        }
    }

    // Leave `alpn_protocols` empty so callers (such as `hyper_rustls::HttpsConnectorBuilder`)
    // can configure `h2` / `http/1.1` ALPN cleanly without tripping pre-defined ALPN assertions.
    let cfg = ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|e| CryptoError::Tls(format!("configure TLS 1.3 versions: {e}")))?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(cfg)
}

/// Build a `rustls::ServerConfig` enforcing TLS 1.3 only, 256-bit AEAD only, and `profile`
/// post-quantum key exchange from PEM-encoded certificate chain and private key bytes.
pub fn build_pq_tls_server_config(
    profile: PqTlsProfile,
    cert_chain_pem: &[u8],
    private_key_pem: &[u8],
) -> Result<ServerConfig, CryptoError> {
    let provider = Arc::new(build_pq_crypto_provider(profile));
    let mut certs = Vec::new();
    for item in CertificateDer::pem_slice_iter(cert_chain_pem) {
        let cert = item.map_err(|e| CryptoError::Tls(format!("invalid server cert PEM: {e}")))?;
        certs.push(cert);
    }
    if certs.is_empty() {
        return Err(CryptoError::Tls(
            "server certificate PEM contained zero certificates".into(),
        ));
    }
    let key = PrivateKeyDer::from_pem_slice(private_key_pem)
        .map_err(|e| CryptoError::Tls(format!("invalid server private key PEM: {e}")))?;

    let mut cfg = ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|e| CryptoError::Tls(format!("configure TLS 1.3 server versions: {e}")))?
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .map_err(|e| CryptoError::Tls(format!("install server cert/key: {e}")))?;
    cfg.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    Ok(cfg)
}

/// Safely read a custom PEM CA bundle from disk (regular file, `<= 64 KiB`, zero symlinks).
pub fn read_tls_ca_pem_file(path: &Path) -> Result<Vec<u8>, CryptoError> {
    let link_meta = std::fs::symlink_metadata(path)
        .map_err(|e| CryptoError::Tls(format!("stat TLS CA file {}: {e}", path.display())))?;
    if link_meta.file_type().is_symlink() {
        return Err(CryptoError::Tls(format!(
            "refusing symlink TLS CA file {}",
            path.display()
        )));
    }
    if !link_meta.file_type().is_file() {
        return Err(CryptoError::Tls(format!(
            "TLS CA path {} must be a regular file",
            path.display()
        )));
    }
    let file = std::fs::File::open(path)
        .map_err(|e| CryptoError::Tls(format!("open TLS CA file {}: {e}", path.display())))?;
    let meta = file
        .metadata()
        .map_err(|e| CryptoError::Tls(format!("fstat TLS CA file {}: {e}", path.display())))?;
    if !meta.file_type().is_file() {
        return Err(CryptoError::Tls(format!(
            "TLS CA path {} must be a regular file",
            path.display()
        )));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        if meta.dev() != link_meta.dev() || meta.ino() != link_meta.ino() {
            return Err(CryptoError::Tls(format!(
                "TLS CA file {} changed during open",
                path.display()
            )));
        }
    }
    if meta.len() > MAX_TLS_CA_PEM_BYTES {
        return Err(CryptoError::Tls(format!(
            "TLS CA file {} exceeds maximum size ({MAX_TLS_CA_PEM_BYTES} bytes)",
            path.display()
        )));
    }
    let mut buf = Vec::new();
    file.take(MAX_TLS_CA_PEM_BYTES + 1)
        .read_to_end(&mut buf)
        .map_err(|e| CryptoError::Tls(format!("read TLS CA file {}: {e}", path.display())))?;
    if buf.len() as u64 > MAX_TLS_CA_PEM_BYTES {
        return Err(CryptoError::Tls(format!(
            "TLS CA file {} exceeds maximum size ({MAX_TLS_CA_PEM_BYTES} bytes)",
            path.display()
        )));
    }
    Ok(buf)
}
