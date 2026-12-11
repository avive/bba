use bba_crypto::{PqTlsProfile, build_pq_tls_client_config, build_pq_tls_server_config};
use rcgen::generate_simple_self_signed;
use rustls::crypto::aws_lc_rs::{self, cipher_suite, kx_group};
use rustls::{
    CipherSuite, ClientConnection, NamedGroup, ProtocolVersion, ServerConfig, ServerConnection,
};
use rustls_pki_types::pem::PemObject as _;
use rustls_pki_types::{CertificateDer, PrivateKeyDer, ServerName};
use std::io::{Read as _, Write as _};
use std::sync::Arc;

fn drive_handshake(
    client: &mut ClientConnection,
    server: &mut ServerConnection,
) -> Result<(), String> {
    let mut c_to_s = Vec::new();
    let mut s_to_c = Vec::new();
    for _ in 0..32 {
        while client.wants_write() {
            client
                .write_tls(&mut c_to_s)
                .map_err(|e| format!("write client tls: {e}"))?;
        }
        if !c_to_s.is_empty() {
            let mut slice = c_to_s.as_slice();
            server
                .read_tls(&mut slice)
                .map_err(|e| format!("read server tls: {e}"))?;
            c_to_s.clear();
            server
                .process_new_packets()
                .map_err(|e| format!("server process packets: {e}"))?;
        }
        while server.wants_write() {
            server
                .write_tls(&mut s_to_c)
                .map_err(|e| format!("write server tls: {e}"))?;
        }
        if !s_to_c.is_empty() {
            let mut slice = s_to_c.as_slice();
            client
                .read_tls(&mut slice)
                .map_err(|e| format!("read client tls: {e}"))?;
            s_to_c.clear();
            client
                .process_new_packets()
                .map_err(|e| format!("client process packets: {e}"))?;
        }
        if !client.is_handshaking() && !server.is_handshaking() {
            return Ok(());
        }
    }
    Err("TLS handshake did not converge".into())
}

#[test]
fn pq_tls_13_negotiates_x25519mlkem768_and_mlkem1024_and_rejects_classical_and_128bit() {
    let ck = generate_simple_self_signed(vec!["localhost".to_string()]).unwrap();
    let cert_pem = ck.cert.pem();
    let key_pem = ck.signing_key.serialize_pem();

    // 1. StrictHybridPq client <-> StrictHybridPq server negotiates TLS 1.3 + AES-256-GCM + X25519MLKEM768.
    let c_cfg = Arc::new(
        build_pq_tls_client_config(PqTlsProfile::StrictHybridPq, Some(cert_pem.as_bytes()))
            .unwrap(),
    );
    let s_cfg = Arc::new(
        build_pq_tls_server_config(
            PqTlsProfile::StrictHybridPq,
            cert_pem.as_bytes(),
            key_pem.as_bytes(),
        )
        .unwrap(),
    );
    let mut client =
        ClientConnection::new(c_cfg, ServerName::try_from("localhost").unwrap()).unwrap();
    let mut server = ServerConnection::new(s_cfg).unwrap();
    drive_handshake(&mut client, &mut server).unwrap();
    assert_eq!(client.protocol_version(), Some(ProtocolVersion::TLSv1_3));
    assert_eq!(
        client.negotiated_cipher_suite().unwrap().suite(),
        CipherSuite::TLS13_AES_256_GCM_SHA384
    );
    assert_eq!(
        client.negotiated_key_exchange_group().unwrap().name(),
        NamedGroup::X25519MLKEM768
    );

    // Confirm application data roundtrip over the PQ TLS 1.3 tunnel.
    client.writer().write_all(b"ping-pq").unwrap();
    let mut wire = Vec::new();
    client.write_tls(&mut wire).unwrap();
    server.read_tls(&mut wire.as_slice()).unwrap();
    server.process_new_packets().unwrap();
    let mut received = [0u8; 7];
    server.reader().read_exact(&mut received).unwrap();
    assert_eq!(&received, b"ping-pq");

    // 2. StrictPureMlKem1024 negotiates CNSA 2.0 Level-5 MLKEM1024 + AES-256-GCM.
    let c_pure = Arc::new(
        build_pq_tls_client_config(PqTlsProfile::StrictPureMlKem1024, Some(cert_pem.as_bytes()))
            .unwrap(),
    );
    let s_pure = Arc::new(
        build_pq_tls_server_config(
            PqTlsProfile::StrictPureMlKem1024,
            cert_pem.as_bytes(),
            key_pem.as_bytes(),
        )
        .unwrap(),
    );
    let mut client2 =
        ClientConnection::new(c_pure, ServerName::try_from("localhost").unwrap()).unwrap();
    let mut server2 = ServerConnection::new(s_pure).unwrap();
    drive_handshake(&mut client2, &mut server2).unwrap();
    assert_eq!(
        client2.negotiated_key_exchange_group().unwrap().name(),
        NamedGroup::MLKEM1024
    );
    assert_eq!(
        client2.negotiated_cipher_suite().unwrap().suite(),
        CipherSuite::TLS13_AES_256_GCM_SHA384
    );

    // 3. StrictHybridPq client MUST reject a classical-only X25519 server.
    let mut classical_provider = aws_lc_rs::default_provider();
    classical_provider.cipher_suites = vec![cipher_suite::TLS13_AES_256_GCM_SHA384];
    classical_provider.kx_groups = vec![kx_group::X25519];
    let certs: Vec<CertificateDer<'static>> = CertificateDer::pem_slice_iter(cert_pem.as_bytes())
        .collect::<Result<_, _>>()
        .unwrap();
    let key = PrivateKeyDer::from_pem_slice(key_pem.as_bytes()).unwrap();
    let classical_server_cfg = Arc::new(
        ServerConfig::builder_with_provider(Arc::new(classical_provider))
            .with_protocol_versions(&[&rustls::version::TLS13])
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(certs.clone(), key.clone_key())
            .unwrap(),
    );
    let c_strict = Arc::new(
        build_pq_tls_client_config(PqTlsProfile::StrictHybridPq, Some(cert_pem.as_bytes()))
            .unwrap(),
    );
    let mut client3 =
        ClientConnection::new(c_strict, ServerName::try_from("localhost").unwrap()).unwrap();
    let mut server3 = ServerConnection::new(classical_server_cfg).unwrap();
    assert!(
        drive_handshake(&mut client3, &mut server3).is_err(),
        "StrictHybridPq must refuse classical-only X25519 server"
    );

    // 4. Even PreferPqTls13 MUST reject a 128-bit AES-128-GCM-only TLS 1.3 server.
    let mut weak_cipher_provider = aws_lc_rs::default_provider();
    weak_cipher_provider.cipher_suites = vec![cipher_suite::TLS13_AES_128_GCM_SHA256];
    weak_cipher_provider.kx_groups = vec![kx_group::X25519MLKEM768];
    let weak_server_cfg = Arc::new(
        ServerConfig::builder_with_provider(Arc::new(weak_cipher_provider))
            .with_protocol_versions(&[&rustls::version::TLS13])
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(certs, key)
            .unwrap(),
    );
    let c_pref = Arc::new(
        build_pq_tls_client_config(PqTlsProfile::PreferPqTls13, Some(cert_pem.as_bytes())).unwrap(),
    );
    let mut client4 =
        ClientConnection::new(c_pref, ServerName::try_from("localhost").unwrap()).unwrap();
    let mut server4 = ServerConnection::new(weak_server_cfg).unwrap();
    assert!(
        drive_handshake(&mut client4, &mut server4).is_err(),
        "BBA TLS 1.3 client must refuse 128-bit AES-128-GCM servers"
    );

    // 5. Strict PQ server profiles MUST refuse a client offering only ChaCha20-Poly1305
    //    (even with valid PQ key exchange), enforcing AES-256-GCM transport policy.
    let mut chacha_only_client_provider = aws_lc_rs::default_provider();
    chacha_only_client_provider.cipher_suites = vec![cipher_suite::TLS13_CHACHA20_POLY1305_SHA256];
    chacha_only_client_provider.kx_groups = vec![kx_group::X25519MLKEM768, kx_group::MLKEM1024];
    let mut roots = rustls::RootCertStore::empty();
    for item in CertificateDer::pem_slice_iter(cert_pem.as_bytes()) {
        roots.add(item.unwrap()).unwrap();
    }
    let chacha_client_cfg = Arc::new(
        rustls::ClientConfig::builder_with_provider(Arc::new(chacha_only_client_provider))
            .with_protocol_versions(&[&rustls::version::TLS13])
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth(),
    );
    for profile in [
        PqTlsProfile::StrictHybridPq,
        PqTlsProfile::StrictPureMlKem1024,
    ] {
        let srv_cfg = Arc::new(
            build_pq_tls_server_config(profile, cert_pem.as_bytes(), key_pem.as_bytes()).unwrap(),
        );
        let mut c5 = ClientConnection::new(
            Arc::clone(&chacha_client_cfg),
            ServerName::try_from("localhost").unwrap(),
        )
        .unwrap();
        let mut s5 = ServerConnection::new(srv_cfg).unwrap();
        assert!(
            drive_handshake(&mut c5, &mut s5).is_err(),
            "strict profile {profile:?} must reject ChaCha20-Poly1305-only clients"
        );
    }
}
