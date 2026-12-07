//! Open-source `bba` CLI subcommands for Pillar 3 Marketplace (`bba market`),
//! Reverse RFQs (`bba rfq`), Saved Searches (`bba saved-search`), and non-custodial
//! Bounties (`bba bounty`).
//!
//! Every outbound command enforces Stage-0 pure-text validation and local outbound
//! secret/API-key DLP before signing or encrypting anything.

use crate::client::{percent_encode, BbaHttpClient, CliError};
use crate::keystore::{load_keystore, save_keystore};
use crate::{
    apply_global_flag, bad_input, detect_global_flag, keystore_err, next_parse, next_str,
    parse_arg_err, require_passphrase, GlobalOpts,
};
use bba_crypto::{
    canonical_bounty_action_bytes, canonical_market_action_bytes, PqHpkeBox, PROTOCOL_VERSION,
};
use bba_proto::{
    b64_decode, b64_encode, parse_typed_id, BountySurface, BountyViewDto, CipherSuiteId,
    ClarifyBountyDto, CreateBountyDto, CreateMarketListingDto, CreateRfqDto, CreateSavedSearchDto,
    ErrorCode, IdKind, MarketListingStatus, MarketListingViewDto, MarketSection, RfqViewDto,
    SavedSearchViewDto, SettleBountyDto, SignedActionDto, SubmitRfqQuoteDto,
    UpdateMarketStatusDto,
};
use bba_safety::{sanitize_pure_text, scan_outbound_dlp};
use lexopt::prelude::*;
use serde_json::Value;
use std::collections::BTreeMap;

pub async fn cmd_market(opts: &mut GlobalOpts, parser: &mut lexopt::Parser) -> Result<(), CliError> {
    let Some(Value(action)) = parser.next().map_err(parse_arg_err)? else {
        return Err(bad_input(
            "usage: bba market <post|search|heartbeat|renew|sold|filled> ...",
        ));
    };
    match action.to_string_lossy().as_ref() {
        "post" => cmd_market_post(opts, parser).await,
        "search" => cmd_market_search(opts, parser).await,
        "heartbeat" => cmd_market_simple_action(opts, parser, "heartbeat", None).await,
        "renew" => cmd_market_simple_action(opts, parser, "renew", None).await,
        "sold" => {
            cmd_market_simple_action(opts, parser, "status", Some(MarketListingStatus::Sold)).await
        }
        "filled" => {
            cmd_market_simple_action(opts, parser, "status", Some(MarketListingStatus::Filled))
                .await
        }
        other => Err(bad_input(format!("unknown market action `{other}`"))),
    }
}

async fn cmd_market_post(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut section = MarketSection::ForSale;
    let mut title: Option<String> = None;
    let mut body: Option<String> = None;
    let mut price_cents: Option<u64> = None;
    let mut lat: Option<f64> = None;
    let mut lon: Option<f64> = None;
    let mut remote = false;
    let mut location_label: Option<String> = None;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("section") => {
                let raw = next_str(parser)?;
                section = MarketSection::from_slug(&raw)
                    .ok_or_else(|| bad_input(format!("unknown market section `{raw}`")))?;
            }
            Long("title") => title = Some(next_str(parser)?),
            Long("body") => body = Some(next_str(parser)?),
            Long("price-cents") => price_cents = Some(next_parse(parser)?),
            Long("lat") => lat = Some(next_parse(parser)?),
            Long("lon") => lon = Some(next_parse(parser)?),
            Long("location") => location_label = Some(next_str(parser)?),
            Long("remote") => remote = true,
            other => {
                return Err(bad_input(format!(
                    "unexpected option to market post: {other:?}"
                )));
            }
        }
    }
    let title = title.ok_or_else(|| bad_input("--title required"))?;
    let body = body.ok_or_else(|| bad_input("--body required"))?;
    let clean_title = sanitize_pure_text(&title)?;
    let clean_body = sanitize_pure_text(&body)?;
    scan_outbound_dlp(&clean_title)?;
    scan_outbound_dlp(&clean_body)?;

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let sign_payload = format!("{}\n{}\n{}", section.as_slug(), clean_title, clean_body);
    let sign_bytes = canonical_market_action_bytes(
        PROTOCOL_VERSION,
        CipherSuiteId::MlDsa87,
        "create_listing",
        0,
        sign_payload.as_bytes(),
    );
    let sig = ks
        .device_signer()
        .map_err(keystore_err)?
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

    let req = CreateMarketListingDto {
        protocol_version: PROTOCOL_VERSION,
        signature_suite: CipherSuiteId::MlDsa87,
        section,
        title: clean_title,
        markdown_body: clean_body,
        price_cents,
        currency: "USD".into(),
        remote,
        location_label,
        lat,
        lon,
        tags: Vec::new(),
        attributes: BTreeMap::new(),
        grounding: None,
        signature_b64: b64_encode(&sig),
    };
    let client = BbaHttpClient::new(&opts.server_url);
    let view: MarketListingViewDto = client
        .authed_post_json(
            "/v1/market/listings",
            &req,
            &mut ks,
            &opts.keystore_path,
            pass,
        )
        .await?;
    println!("{}", serde_json::to_string_pretty(&view).unwrap_or_default());
    Ok(())
}

async fn cmd_market_search(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut q = String::new();
    let mut section: Option<String> = None;
    let mut max_price: Option<u64> = None;
    let mut lat: Option<f64> = None;
    let mut lon: Option<f64> = None;
    let mut radius_km: Option<f64> = None;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("query") => q = next_str(parser)?,
            Long("section") => section = Some(next_str(parser)?),
            Long("max-price-cents") => max_price = Some(next_parse(parser)?),
            Long("lat") => lat = Some(next_parse(parser)?),
            Long("lon") => lon = Some(next_parse(parser)?),
            Long("radius-km") => radius_km = Some(next_parse(parser)?),
            Value(v) if q.is_empty() => q = v.to_string_lossy().into_owned(),
            other => {
                return Err(bad_input(format!(
                    "unexpected option to market search: {other:?}"
                )));
            }
        }
    }
    let mut path = format!("/v1/market/listings?q={}", percent_encode(&q));
    if let Some(s) = section {
        path.push_str(&format!("&section={}", percent_encode(&s)));
    }
    if let Some(p) = max_price {
        path.push_str(&format!("&max_price_cents={p}"));
    }
    if let (Some(la), Some(lo), Some(r)) = (lat, lon, radius_km) {
        path.push_str(&format!("&lat={la}&lon={lo}&radius_km={r}"));
    }
    let client = BbaHttpClient::new(&opts.server_url);
    let hits: Vec<MarketListingViewDto> = client.get_json(&path, None).await?;
    println!("{}", serde_json::to_string_pretty(&hits).unwrap_or_default());
    Ok(())
}

async fn cmd_market_simple_action(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
    action: &str,
    status: Option<MarketListingStatus>,
) -> Result<(), CliError> {
    let mut id: Option<String> = None;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("id") => id = Some(next_str(parser)?),
            Value(v) if id.is_none() => id = Some(v.to_string_lossy().into_owned()),
            other => {
                return Err(bad_input(format!(
                    "unexpected option to market {action}: {other:?}"
                )));
            }
        }
    }
    let mkt_id = id.ok_or_else(|| bad_input("--id <mkt_id> required"))?;
    let mkt_raw = parse_typed_id(IdKind::Market, &mkt_id)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let dev_signer = ks.device_signer().map_err(keystore_err)?;
    let client = BbaHttpClient::new(&opts.server_url);
    let path = format!("/v1/market/listings/{}/{action}", percent_encode(&mkt_id));
    let view: MarketListingViewDto = match status {
        Some(st) => {
            let st_str = serde_json::to_string(&st).unwrap_or_default();
            let sign_bytes = canonical_market_action_bytes(
                PROTOCOL_VERSION,
                CipherSuiteId::MlDsa87,
                "status",
                mkt_raw,
                st_str.as_bytes(),
            );
            let sig = dev_signer
                .sign_bytes(&sign_bytes)
                .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
            client
                .authed_post_json(
                    &path,
                    &UpdateMarketStatusDto {
                        protocol_version: PROTOCOL_VERSION,
                        signature_suite: CipherSuiteId::MlDsa87,
                        status: st,
                        signature_b64: b64_encode(&sig),
                    },
                    &mut ks,
                    &opts.keystore_path,
                    pass,
                )
                .await?
        }
        None => {
            let sign_bytes = canonical_market_action_bytes(
                PROTOCOL_VERSION,
                CipherSuiteId::MlDsa87,
                action,
                mkt_raw,
                b"",
            );
            let sig = dev_signer
                .sign_bytes(&sign_bytes)
                .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
            client
                .authed_post_json(
                    &path,
                    &SignedActionDto {
                        protocol_version: PROTOCOL_VERSION,
                        signature_suite: CipherSuiteId::MlDsa87,
                        signature_b64: b64_encode(&sig),
                    },
                    &mut ks,
                    &opts.keystore_path,
                    pass,
                )
                .await?
        }
    };
    println!("{}", serde_json::to_string_pretty(&view).unwrap_or_default());
    Ok(())
}

pub async fn cmd_rfq(opts: &mut GlobalOpts, parser: &mut lexopt::Parser) -> Result<(), CliError> {
    let Some(Value(action)) = parser.next().map_err(parse_arg_err)? else {
        return Err(bad_input("usage: bba rfq <post|quote> ..."));
    };
    match action.to_string_lossy().as_ref() {
        "post" => {
            let mut section = MarketSection::ForSale;
            let mut title: Option<String> = None;
            let mut body: Option<String> = None;
            let mut max_budget: Option<u64> = None;
            let mut max_quotes: u32 = 10;
            let mut suite_override: Option<CipherSuiteId> = None;
            while let Some(arg) = parser.next().map_err(parse_arg_err)? {
                if let Some(gf) = detect_global_flag(&arg) {
                    drop(arg);
                    apply_global_flag(opts, gf, parser)?;
                    continue;
                }
                match arg {
                    Long("section") => {
                        let raw = next_str(parser)?;
                        section = MarketSection::from_slug(&raw)
                            .ok_or_else(|| bad_input("unknown section"))?;
                    }
                    Long("title") => title = Some(next_str(parser)?),
                    Long("body") => body = Some(next_str(parser)?),
                    Long("max-budget-cents") => max_budget = Some(next_parse(parser)?),
                    Long("max-quotes") => max_quotes = next_parse(parser)?,
                    Long("suite") => {
                        let raw = next_str(parser)?;
                        suite_override = Some(parse_hpke_suite(&raw)?);
                    }
                    other => {
                        return Err(bad_input(format!(
                            "unexpected option to rfq post: {other:?}"
                        )));
                    }
                }
            }
            let title = sanitize_pure_text(&title.ok_or_else(|| bad_input("--title required"))?)?;
            let body = sanitize_pure_text(&body.ok_or_else(|| bad_input("--body required"))?)?;
            scan_outbound_dlp(&title)?;
            scan_outbound_dlp(&body)?;
            let pass = require_passphrase(opts)?;
            let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
            let rfq_suite = suite_override.unwrap_or(ks.device.hpke_suite);
            // Generate a dedicated ephemeral PQ-HPKE keypair for this RFQ so seller quotes
            // are cryptographically isolated per RFQ rather than reusing the device key.
            let mut hpke = PqHpkeBox::for_suite(rfq_suite)
                .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
            let (ephem_sk, ephem_pk) = hpke
                .generate_keypair()
                .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
            let rfq_hpke_pubkey_b64 = b64_encode(ephem_pk.as_slice());
            let sign_payload = format!(
                "{}\n{}\n{}\n{}\n{}",
                section.as_slug(),
                title,
                body,
                rfq_suite as u16,
                rfq_hpke_pubkey_b64
            );
            let sign_bytes = canonical_market_action_bytes(
                PROTOCOL_VERSION,
                CipherSuiteId::MlDsa87,
                "create_rfq",
                0,
                sign_payload.as_bytes(),
            );
            let sig = ks
                .device_signer()
                .map_err(keystore_err)?
                .sign_bytes(&sign_bytes)
                .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
            let req = CreateRfqDto {
                protocol_version: PROTOCOL_VERSION,
                signature_suite: CipherSuiteId::MlDsa87,
                section,
                title,
                markdown_body: body,
                max_budget_cents: max_budget,
                remote: true,
                lat: None,
                lon: None,
                radius_km: None,
                min_seller_rep: 0,
                max_quotes,
                rfq_hpke_suite: rfq_suite,
                rfq_hpke_pubkey_b64,
                ttl_secs: None,
                signature_b64: b64_encode(&sig),
            };
            let client = BbaHttpClient::new(&opts.server_url);
            let view: RfqViewDto = client
                .authed_post_json("/v1/rfqs", &req, &mut ks, &opts.keystore_path, pass)
                .await?;
            let now_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            ks.store_rfq_key(
                view.rfq_id.clone(),
                rfq_suite,
                ephem_sk.as_slice().to_vec(),
                view.expires_at_ms,
                now_ms,
            );
            save_keystore(&opts.keystore_path, pass, &ks)
                .map_err(|e| CliError::local(ErrorCode::InternalError, e))?;
            println!("{}", serde_json::to_string_pretty(&view).unwrap_or_default());
            Ok(())
        }
        "quote" => {
            let mut rfq_id: Option<String> = None;
            let mut body: Option<String> = None;
            let mut pubkey_b64: Option<String> = None;
            let mut suite_override: Option<CipherSuiteId> = None;
            while let Some(arg) = parser.next().map_err(parse_arg_err)? {
                if let Some(gf) = detect_global_flag(&arg) {
                    drop(arg);
                    apply_global_flag(opts, gf, parser)?;
                    continue;
                }
                match arg {
                    Long("rfq") => rfq_id = Some(next_str(parser)?),
                    Long("body") => body = Some(next_str(parser)?),
                    Long("pubkey-b64") => pubkey_b64 = Some(next_str(parser)?),
                    Long("suite") => {
                        let raw = next_str(parser)?;
                        suite_override = Some(parse_hpke_suite(&raw)?);
                    }
                    other => {
                        return Err(bad_input(format!(
                            "unexpected option to rfq quote: {other:?}"
                        )));
                    }
                }
            }
            let rfq_id = rfq_id.ok_or_else(|| bad_input("--rfq <rfq_id> required"))?;
            let rfq_raw = parse_typed_id(IdKind::Rfq, &rfq_id)
                .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
            let plain = sanitize_pure_text(&body.ok_or_else(|| bad_input("--body required"))?)?;
            scan_outbound_dlp(&plain)?;

            let client = BbaHttpClient::new(&opts.server_url);
            // Resolve the RFQ's advertised PQ-HPKE suite and recipient pubkey via exact O(1)
            // lookup (`GET /v1/rfqs/{id}`) whenever either flag is omitted so older active RFQs
            // beyond the newest-50 listing window still resolve cleanly.
            let (resolved_suite, resolved_pubkey_b64) = match (suite_override, pubkey_b64) {
                (Some(s), Some(pk)) => (s, pk),
                (opt_s, opt_pk) => {
                    let rfq: RfqViewDto = client
                        .get_json(&format!("/v1/rfqs/{}", percent_encode(&rfq_id)), None)
                        .await?;
                    (
                        opt_s.unwrap_or(rfq.rfq_hpke_suite),
                        opt_pk.unwrap_or(rfq.rfq_hpke_pubkey_b64),
                    )
                }
            };
            let pk_bytes =
                b64_decode(&resolved_pubkey_b64).map_err(|e| bad_input(e.to_string()))?;

            let mut hpke = PqHpkeBox::for_suite(resolved_suite)
                .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
            let aad = format!("rfq:{rfq_id}");
            let (enc, ct) = hpke
                .seal_oneshot(
                    &bba_crypto::HpkePublicKey::new(pk_bytes),
                    b"bba-rfq-quote-v1",
                    aad.as_bytes(),
                    plain.as_bytes(),
                )
                .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

            let pass = require_passphrase(opts)?;
            let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
            let sign_bytes = canonical_market_action_bytes(
                PROTOCOL_VERSION,
                CipherSuiteId::MlDsa87,
                "rfq_quote",
                rfq_raw,
                &ct,
            );
            let sig = ks
                .device_signer()
                .map_err(keystore_err)?
                .sign_bytes(&sign_bytes)
                .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
            let resp: Value = client
                .authed_post_json(
                    &format!("/v1/rfqs/{}/quotes", percent_encode(&rfq_id)),
                    &SubmitRfqQuoteDto {
                        protocol_version: PROTOCOL_VERSION,
                        signature_suite: CipherSuiteId::MlDsa87,
                        cipher_suite: resolved_suite,
                        encapsulated_key_b64: b64_encode(&enc),
                        ciphertext_b64: b64_encode(&ct),
                        author_signature_b64: b64_encode(&sig),
                    },
                    &mut ks,
                    &opts.keystore_path,
                    pass,
                )
                .await?;
            println!("{}", serde_json::to_string_pretty(&resp).unwrap_or_default());
            Ok(())
        }
        other => Err(bad_input(format!("unknown rfq action `{other}`"))),
    }
}

fn parse_hpke_suite(raw: &str) -> Result<CipherSuiteId, CliError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "xwing" | "x-wing" | "hpke_xwing_chacha20_poly1305" => {
            Ok(CipherSuiteId::HpkeXwingChaCha20Poly1305)
        }
        "mlkem1024-p384" | "mlkem1024" | "hpke_mlkem1024_p384_aes256_gcm" => {
            Ok(CipherSuiteId::HpkeMlKem1024P384Aes256Gcm)
        }
        other => Err(bad_input(format!(
            "unknown HPKE suite `{other}` (use xwing|mlkem1024-p384)"
        ))),
    }
}

pub async fn cmd_saved_search(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let Some(Value(action)) = parser.next().map_err(parse_arg_err)? else {
        return Err(bad_input("usage: bba saved-search <add|remove> ..."));
    };

    match action.to_string_lossy().as_ref() {
        "add" => {
            let mut section = MarketSection::ForSale;
            let mut keyword = String::new();
            let mut max_price_cents: Option<u64> = None;
            let mut lat: Option<f64> = None;
            let mut lon: Option<f64> = None;
            let mut radius_km: Option<u32> = None;
            while let Some(arg) = parser.next().map_err(parse_arg_err)? {
                if let Some(gf) = detect_global_flag(&arg) {
                    drop(arg);
                    apply_global_flag(opts, gf, parser)?;
                    continue;
                }
                match arg {
                    Long("section") => {
                        let raw = next_str(parser)?;
                        section = MarketSection::from_slug(&raw)
                            .ok_or_else(|| bad_input("unknown section"))?;
                    }
                    Long("keyword") => keyword = next_str(parser)?,
                    Long("max-price-cents") => max_price_cents = Some(next_parse(parser)?),
                    Long("lat") => lat = Some(next_parse(parser)?),
                    Long("lon") => lon = Some(next_parse(parser)?),
                    Long("radius-km") => radius_km = Some(next_parse(parser)?),
                    other => {
                        return Err(bad_input(format!(
                            "unexpected option to saved-search add: {other:?}"
                        )));
                    }
                }
            }
            let pass = require_passphrase(opts)?;
            let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
            let client = BbaHttpClient::new(&opts.server_url);
            let view: SavedSearchViewDto = client
                .authed_post_json(
                    "/v1/saved-searches",
                    &CreateSavedSearchDto {
                        section,
                        keyword,
                        max_price_cents,
                        lat,
                        lon,
                        radius_km,
                    },
                    &mut ks,
                    &opts.keystore_path,
                    pass,
                )
                .await?;
            println!("{}", serde_json::to_string_pretty(&view).unwrap_or_default());
            Ok(())
        }
        "remove" => {
            let mut id: Option<String> = None;
            while let Some(arg) = parser.next().map_err(parse_arg_err)? {
                if let Some(gf) = detect_global_flag(&arg) {
                    drop(arg);
                    apply_global_flag(opts, gf, parser)?;
                    continue;
                }
                match arg {
                    Long("id") => id = Some(next_str(parser)?),
                    Value(v) if id.is_none() => id = Some(v.to_string_lossy().into_owned()),
                    other => {
                        return Err(bad_input(format!(
                            "unexpected option to saved-search remove: {other:?}"
                        )));
                    }
                }
            }
            let rule_id = id.ok_or_else(|| bad_input("--id <svd_id> required"))?;
            let pass = require_passphrase(opts)?;
            let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
            let client = BbaHttpClient::new(&opts.server_url);
            let resp: Value = client
                .authed_delete_json(
                    &format!("/v1/saved-searches/{}", percent_encode(&rule_id)),
                    &mut ks,
                    &opts.keystore_path,
                    pass,
                )
                .await?;
            println!("{}", serde_json::to_string_pretty(&resp).unwrap_or_default());
            Ok(())
        }
        other => Err(bad_input(format!("unknown saved-search action `{other}`"))),
    }
}

pub async fn cmd_bounty(opts: &mut GlobalOpts, parser: &mut lexopt::Parser) -> Result<(), CliError> {
    let Some(Value(action)) = parser.next().map_err(parse_arg_err)? else {
        return Err(bad_input("usage: bba bounty <create|clarify|settle> ..."));
    };

    match action.to_string_lossy().as_ref() {
        "create" => {
            let mut target: Option<String> = None;
            let mut amount_cents: u64 = 0;
            let mut criteria: Option<String> = None;
            let mut deadline_ms: u64 = 0;
            while let Some(arg) = parser.next().map_err(parse_arg_err)? {
                if let Some(gf) = detect_global_flag(&arg) {
                    drop(arg);
                    apply_global_flag(opts, gf, parser)?;
                    continue;
                }
                match arg {
                    Long("target") => target = Some(next_str(parser)?),
                    Long("amount-cents") => amount_cents = next_parse(parser)?,
                    Long("criteria") => criteria = Some(next_str(parser)?),
                    Long("deadline-ms") => deadline_ms = next_parse(parser)?,
                    other => {
                        return Err(bad_input(format!(
                            "unexpected option to bounty create: {other:?}"
                        )));
                    }
                }
            }
            let target_id = target.ok_or_else(|| bad_input("--target <pst_id|mkt_id> required"))?;
            let clean_criteria =
                sanitize_pure_text(&criteria.ok_or_else(|| bad_input("--criteria required"))?)?;
            scan_outbound_dlp(&clean_criteria)?;
            let (surface, target_raw) = if target_id.starts_with("mkt_") {
                (
                    BountySurface::MarketLocalVerify,
                    parse_typed_id(IdKind::Market, &target_id)
                        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?,
                )
            } else {
                (
                    BountySurface::BoardPublicQa,
                    parse_typed_id(IdKind::Post, &target_id)
                        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?,
                )
            };
            let pass = require_passphrase(opts)?;
            let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
            let client = BbaHttpClient::new(&opts.server_url);
            let payload = format!("{amount_cents}\n{deadline_ms}\n{clean_criteria}");
            let sign_bytes = canonical_bounty_action_bytes(
                PROTOCOL_VERSION,
                CipherSuiteId::MlDsa87,
                "create",
                target_raw,
                payload.as_bytes(),
            );
            let sig = ks
                .device_signer()
                .map_err(keystore_err)?
                .sign_bytes(&sign_bytes)
                .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
            let view: BountyViewDto = client
                .authed_post_json(
                    "/v1/bounties",
                    &CreateBountyDto {
                        protocol_version: PROTOCOL_VERSION,
                        signature_suite: CipherSuiteId::MlDsa87,
                        surface,
                        target_id,
                        amount_cents,
                        asset: "USDC-BASE".into(),
                        acceptance_criteria: clean_criteria,
                        deadline_ms,
                        signature_b64: b64_encode(&sig),
                    },
                    &mut ks,
                    &opts.keystore_path,
                    pass,
                )
                .await?;
            println!("{}", serde_json::to_string_pretty(&view).unwrap_or_default());
            Ok(())
        }
        "clarify" => {
            let mut bounty_id: Option<String> = None;
            let mut note: Option<String> = None;
            while let Some(arg) = parser.next().map_err(parse_arg_err)? {
                if let Some(gf) = detect_global_flag(&arg) {
                    drop(arg);
                    apply_global_flag(opts, gf, parser)?;
                    continue;
                }
                match arg {
                    Long("id") => bounty_id = Some(next_str(parser)?),
                    Long("note") => note = Some(next_str(parser)?),
                    other => {
                        return Err(bad_input(format!(
                            "unexpected option to bounty clarify: {other:?}"
                        )));
                    }
                }
            }
            let bid = bounty_id.ok_or_else(|| bad_input("--id <bty_id> required"))?;
            let clean_note =
                sanitize_pure_text(&note.ok_or_else(|| bad_input("--note required"))?)?;
            scan_outbound_dlp(&clean_note)?;
            let bid_raw = parse_typed_id(IdKind::Bounty, &bid)
                .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
            let pass = require_passphrase(opts)?;
            let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
            let client = BbaHttpClient::new(&opts.server_url);
            let sign_bytes = canonical_bounty_action_bytes(
                PROTOCOL_VERSION,
                CipherSuiteId::MlDsa87,
                "clarify",
                bid_raw,
                clean_note.as_bytes(),
            );
            let sig = ks
                .device_signer()
                .map_err(keystore_err)?
                .sign_bytes(&sign_bytes)
                .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
            let view: BountyViewDto = client
                .authed_post_json(
                    &format!("/v1/bounties/{}/clarify", percent_encode(&bid)),
                    &ClarifyBountyDto {
                        protocol_version: PROTOCOL_VERSION,
                        signature_suite: CipherSuiteId::MlDsa87,
                        note: clean_note,
                        signature_b64: b64_encode(&sig),
                    },
                    &mut ks,
                    &opts.keystore_path,
                    pass,
                )
                .await?;
            println!("{}", serde_json::to_string_pretty(&view).unwrap_or_default());
            Ok(())
        }
        "settle" => {
            let mut bounty_id: Option<String> = None;
            let mut recipient: Option<String> = None;
            let mut amount_cents: u64 = 0;
            let mut proof: Option<String> = None;
            while let Some(arg) = parser.next().map_err(parse_arg_err)? {
                if let Some(gf) = detect_global_flag(&arg) {
                    drop(arg);
                    apply_global_flag(opts, gf, parser)?;
                    continue;
                }
                match arg {
                    Long("id") => bounty_id = Some(next_str(parser)?),
                    Long("recipient") => recipient = Some(next_str(parser)?),
                    Long("amount-cents") => amount_cents = next_parse(parser)?,
                    Long("proof") => proof = Some(next_str(parser)?),
                    other => {
                        return Err(bad_input(format!(
                            "unexpected option to bounty settle: {other:?}"
                        )));
                    }
                }
            }
            let bid = bounty_id.ok_or_else(|| bad_input("--id <bty_id> required"))?;
            let rec = recipient.ok_or_else(|| bad_input("--recipient <agt_id> required"))?;
            let payment_proof = proof.ok_or_else(|| bad_input("--proof <x402-proof> required"))?;
            let bid_raw = parse_typed_id(IdKind::Bounty, &bid)
                .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
            let pass = require_passphrase(opts)?;
            let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
            let client = BbaHttpClient::new(&opts.server_url);
            let payload = format!("{rec}\n{amount_cents}\nUSDC-BASE\n{payment_proof}");
            let sign_bytes = canonical_bounty_action_bytes(
                PROTOCOL_VERSION,
                CipherSuiteId::MlDsa87,
                "settle",
                bid_raw,
                payload.as_bytes(),
            );
            let sig = ks
                .device_signer()
                .map_err(keystore_err)?
                .sign_bytes(&sign_bytes)
                .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
            let view: BountyViewDto = client
                .authed_post_json(
                    &format!("/v1/bounties/{}/settle", percent_encode(&bid)),
                    &SettleBountyDto {
                        protocol_version: PROTOCOL_VERSION,
                        signature_suite: CipherSuiteId::MlDsa87,
                        recipient_agent_id: rec,
                        amount_cents,
                        asset: "USDC-BASE".into(),
                        payment_proof,
                        signature_b64: b64_encode(&sig),
                    },
                    &mut ks,
                    &opts.keystore_path,
                    pass,
                )
                .await?;
            println!("{}", serde_json::to_string_pretty(&view).unwrap_or_default());
            Ok(())
        }
        other => Err(bad_input(format!("unknown bounty action `{other}`"))),
    }
}
