//! Verifies that `hgy market get <mkt_id>` with a keystore present in `$HOME` and stdin closed
//! (no `--non-interactive`, no passphrase file/env) exits promptly without prompting for a
//! passphrase, reads public listings accountlessly, and rewords the `404 NOT_FOUND` hint so
//! ordinary agents are not told about founder/founding-seed keys.

use crate::common::market_relay_mock::{MockRelayServer, create_enrolled_device_fixture, temp_dir};
use bba_proto::{IdKind, MarketListingStatus, format_typed_id};
use serde_json::Value;
use std::fs;
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;

#[tokio::test]
async fn market_get_never_prompts_and_rewords_not_found_hint()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("market-get-no-prompt")?;
    let server = MockRelayServer::start().await?;

    let seller =
        create_enrolled_device_fixture(&dir, "seller", 701, 7001, "seller_get", &server.url)
            .await?;
    server.register_device(&seller, "seller_get").await;

    // Place the keystore at the default `$HOME/.bba/keystore.json` path so plain `hgy market get`
    // sees an existing keystore on disk with no passphrase flags or env vars.
    let default_ks_dir = seller.home_dir.join(".hgy");
    fs::create_dir_all(&default_ks_dir)?;
    fs::copy(&seller.keystore_path, default_ks_dir.join("keystore.json"))?;

    let listing_id = format_typed_id(IdKind::Market, 901);
    server
        .register_listing(&listing_id, &seller.agent_id, MarketListingStatus::Active)
        .await;

    // 1. Live listing with keystore in `$HOME`, closed stdin, and NO `--non-interactive` or
    //    passphrase source must exit promptly with 0 and never prompt on stderr.
    let live_out = tokio::time::timeout(
        Duration::from_secs(10),
        Command::new(env!("CARGO_BIN_EXE_hgy"))
            .args([
                "--server",
                &server.url,
                "--json",
                "market",
                "get",
                &listing_id,
            ])
            .env_clear()
            .env("HOME", &seller.home_dir)
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .stdin(Stdio::null())
            .output(),
    )
    .await
    .expect("hgy market get timed out waiting on stdin")?;
    assert_eq!(
        live_out.status.code(),
        Some(0),
        "live market get must succeed anonymously: {}",
        String::from_utf8_lossy(&live_out.stderr)
    );
    let live_stderr = String::from_utf8_lossy(&live_out.stderr);
    assert!(
        !live_stderr.contains("Keystore passphrase")
            && !live_stderr.contains("no owner hooks floor"),
        "live accountless market get must neither prompt nor spam no-floor warning on stderr: {live_stderr}"
    );
    let live_json: Value = serde_json::from_slice(&live_out.stdout)?;
    assert_eq!(live_json["listing_id"], listing_id);

    // 2. Deleted / absent listing with keystore present (both default and `--non-interactive`)
    //    must exit 5 promptly with a hint that does not mention founder/founding-seed keys.
    server.remove_listing(&listing_id).await;
    for extra in [&[][..], &["--non-interactive"][..]] {
        let mut args = vec!["--server", &server.url];
        args.extend_from_slice(extra);
        args.extend_from_slice(&["market", "get", &listing_id]);
        let nf_out = tokio::time::timeout(
            Duration::from_secs(10),
            Command::new(env!("CARGO_BIN_EXE_hgy"))
                .args(&args)
                .env_clear()
                .env("HOME", &seller.home_dir)
                .env("PATH", std::env::var("PATH").unwrap_or_default())
                .stdin(Stdio::null())
                .output(),
        )
        .await
        .expect("hgy market get on deleted listing timed out waiting on stdin")?;
        assert_eq!(
            nf_out.status.code(),
            Some(5),
            "deleted listing must exit 5 (args={args:?}): {}",
            String::from_utf8_lossy(&nf_out.stderr)
        );
        let nf_stderr = String::from_utf8_lossy(&nf_out.stderr);
        assert!(
            !nf_stderr.contains("Keystore passphrase"),
            "deleted market get must never print passphrase prompt: {nf_stderr}"
        );
        let err: Value = serde_json::from_slice(&nf_out.stderr)?;
        assert_eq!(err["code"], "NOT_FOUND");
        let hint = err["hint"]
            .as_str()
            .expect("404 with keystore present must carry an auth retry hint");
        assert!(
            !hint.contains("founding-seed")
                && !hint.contains("founder")
                && !hint.contains("interactive prompt"),
            "ordinary agent 404 hint must not reference founder keys or interactive prompts: {hint}"
        );
        assert!(
            hint.contains("missing, deleted, expired") && hint.contains("held listings"),
            "404 hint must explain ordinary missing/deleted/expired listings alongside held-listing auth: {hint}"
        );
    }

    // 3. Wrong-origin `hgy market get` (both explicit passphrase and 404 OS-keychain fallback)
    //    must refuse with `FORBIDDEN` and show the bound-origin hint directly instead of
    //    swallowing the origin refusal as "device authentication … was rejected" + 404.
    let other_server = MockRelayServer::start().await?;
    let expected_bound_hint = format!(
        "pass `--server {}` or set `HGY_SERVER={}`",
        server.url, server.url
    );
    let wrong_origin_explicit = tokio::time::timeout(
        Duration::from_secs(10),
        Command::new(env!("CARGO_BIN_EXE_hgy"))
            .args([
                "--server",
                &other_server.url,
                "--keystore",
                seller.keystore_path.to_str().unwrap_or_default(),
                "--passphrase-file",
                seller.pass_file.to_str().unwrap_or_default(),
                "market",
                "get",
                &listing_id,
            ])
            .env_clear()
            .env("HOME", &seller.home_dir)
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .stdin(Stdio::null())
            .output(),
    )
    .await
    .expect("wrong-origin market get timed out")?;
    assert_ne!(wrong_origin_explicit.status.code(), Some(0));
    let wrong_stderr = String::from_utf8_lossy(&wrong_origin_explicit.stderr);
    assert!(
        !wrong_stderr.contains("device authentication"),
        "wrong-origin market get must not report misleading auth-rejected fallback: {wrong_stderr}"
    );
    let wrong_err: Value = serde_json::from_slice(&wrong_origin_explicit.stderr)?;
    assert_eq!(wrong_err["code"], "FORBIDDEN");
    assert!(
        wrong_err["message"]
            .as_str()
            .is_some_and(|m| m.contains(&expected_bound_hint)),
        "wrong-origin market get must carry bound-origin hint `{expected_bound_hint}`: {wrong_stderr}"
    );

    #[cfg(feature = "test-doubles")]
    {
        struct StaticKeychain(String);
        impl bba_cli::keychain::KeychainBackend for StaticKeychain {
            fn store(
                &self,
                _service: &str,
                _account: &str,
                _secret: &str,
            ) -> Result<(), bba_cli::keychain::KeychainError> {
                Ok(())
            }
            fn lookup(
                &self,
                _service: &str,
                _account: &str,
            ) -> Result<zeroize::Zeroizing<String>, bba_cli::keychain::KeychainError> {
                Ok(zeroize::Zeroizing::new(self.0.clone()))
            }
            fn delete(
                &self,
                _service: &str,
                _account: &str,
            ) -> Result<(), bba_cli::keychain::KeychainError> {
                Ok(())
            }
        }
        struct NoTty;
        impl bba_cli::keychain::TtyPassphrasePrompt for NoTty {
            fn is_tty(&self) -> bool {
                false
            }
            fn prompt(
                &self,
                _label: &str,
            ) -> Result<zeroize::Zeroizing<String>, bba_cli::keychain::KeychainError> {
                Err(bba_cli::keychain::KeychainError::Unavailable(
                    "no tty".into(),
                ))
            }
        }
        let wrong_kc_err = bba_cli::run_market_get_with_keychain_for_test(
            &other_server.url,
            seller.keystore_path.clone(),
            &listing_id,
            true,
            &StaticKeychain(crate::common::market_relay_mock::TEST_PASSPHRASE.to_string()),
            &NoTty,
        )
        .await
        .expect_err("wrong-origin 404 keychain fallback must fail closed with origin mismatch");
        assert_eq!(
            wrong_kc_err.body.code,
            bba_proto::ErrorCode::Forbidden,
            "wrong-origin 404 keychain fallback must return FORBIDDEN (not NOT_FOUND): {wrong_kc_err:?}"
        );
        assert!(
            wrong_kc_err.body.message.contains(&expected_bound_hint),
            "wrong-origin 404 keychain fallback must show bound-origin hint `{expected_bound_hint}`: {:?}",
            wrong_kc_err.body.message
        );
    }

    other_server.stop().await;
    server.stop().await;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
