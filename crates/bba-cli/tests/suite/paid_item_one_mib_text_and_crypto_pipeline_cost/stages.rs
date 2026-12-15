use super::*;

// ---------------------------------------------------------------------------------------------
// The stages.
// ---------------------------------------------------------------------------------------------

pub(super) const STAGE_1: &str = "1 seller text check";
pub(super) const STAGE_2: &str = "2 seller encrypt and create request";
pub(super) const STAGE_3: &str = "3 key seals and delivery request";
pub(super) const STAGE_4: &str = "4 buyer fetch, open and check";
pub(super) const STAGE_TOTAL: &str = "total";
pub(super) const STAGE_ONCE: &str = "size-independent";

pub(super) struct ItemSealed {
    pub(super) k_item: [u8; 32],
    pub(super) aad: Vec<u8>,
    pub(super) nonce: [u8; 12],
    pub(super) content_sha384: [u8; 48],
    pub(super) key_commitment: [u8; 48],
    pub(super) content_b64: String,
}

/// The first buyer of a delivery and its seals as wire DTOs, which the content response carries.
pub(super) struct FirstBuyerSeals {
    pub(super) buyer_agent_id: String,
    pub(super) dtos: Vec<DeviceInboxSealDto>,
}

pub(super) fn measure_body(label: &'static str, body: &str, ctx: &Fixed) -> Result<Rows, String> {
    let mut rows = Rows::new(label);
    let seller_total = stage_seller_check(&mut rows, body, ctx)?;
    let (sealed, create_total) = stage_seller_encrypt(&mut rows, body, ctx)?;
    let first_buyer = stage_seals(&mut rows, ctx, &sealed.k_item)?;
    let buyer_total = stage_buyer(&mut rows, body, ctx, &sealed, &first_buyer)?;
    rows.time(
        STAGE_TOTAL,
        "seller CPU: text check + encrypt + hash + commit + base64 + sign + JSON",
        seller_total + create_total,
    );
    rows.time(
        STAGE_TOTAL,
        "buyer CPU: parse + decode + open seal + commit + hash + decrypt + UTF-8 + check + scan + fence",
        buyer_total,
    );
    Ok(rows)
}

/// Stage 1: what `hgy item create` checks before anything leaves the device. Returns the time
/// of the chunked check.
pub(super) fn stage_seller_check(
    rows: &mut Rows,
    body: &str,
    ctx: &Fixed,
) -> Result<Duration, String> {
    let ranges = chunk_ranges(body, PURE_TEXT_OVERLAP_BYTES);
    rows.count(STAGE_1, "chunks (60 KiB, 256 B overlap)", ranges.len());
    rows.bytes(
        STAGE_1,
        "bytes through the sanitizer",
        ranges.iter().map(ExactSizeIterator::len).sum(),
    );

    let (t_dlp, whole_dlp) = median_time(RUNS, || scan_outbound_dlp(body));
    whole_dlp.map_err(|e| format!("[{}] clean body refused by whole-text DLP: {e}", rows.label))?;
    rows.time(STAGE_1, "whole-text DLP alone", t_dlp);

    let (t_check, checked) = median_time(RUNS, || {
        chunked_text_check(body, MAX_ITEM_PLAINTEXT_BYTES, PURE_TEXT_OVERLAP_BYTES)
    });
    let chunks = checked.map_err(|r| {
        format!(
            "[{}] the clean body did not pass the chunked check: {}",
            rows.label,
            r.describe()
        )
    })?;
    ensure(
        chunks == ranges.len(),
        format!("chunk count {chunks} != {}", ranges.len()),
    )?;
    rows.time(STAGE_1, "chunked check, clean body (passes)", t_check);

    let pre_send = serde_json::to_vec(&json!({
        "hook": "pre_send",
        "command": "item create",
        "target": ctx.item_id,
        "fields": { "body": body },
    }))
    .map_err(|e| format!("pre_send payload: {e}"))?;
    let (t_hook, read) = median_time(RUNS, || pipe_through_stand_in_hook(&pre_send));
    let read = read?;
    ensure(
        read == pre_send.len(),
        format!("stand-in read {read} of {} B", pre_send.len()),
    )?;
    rows.bytes(STAGE_1, "[pre_send] payload, whole file", pre_send.len());
    rows.time(
        STAGE_1,
        "[pre_send] payload piped to a stand-in process",
        t_hook,
    );

    for case in boundary_cases() {
        for overlap in [PURE_TEXT_OVERLAP_BYTES, 0] {
            let planted = straddle(body, &case.token, case.lead, case.edge_index, overlap)?;
            let outcome = chunked_text_check(&planted.body, MAX_ITEM_PLAINTEXT_BYTES, overlap);
            let shown = match &outcome {
                Ok(_) => "MISSED (passed the check)".to_string(),
                Err(r) => r.describe(),
            };
            let where_ = format!(
                "token {}..{} across edge {} after chunk {}",
                planted.token.start, planted.token.end, planted.edge, planted.chunk_before
            );
            let metric = if overlap == 0 {
                format!("{} (control: zero overlap)", case.name)
            } else {
                format!("{} (256 B overlap)", case.name)
            };
            rows.text(STAGE_1, metric, format!("{shown}; {where_}"));
            if case.must_be_caught && overlap == PURE_TEXT_OVERLAP_BYTES {
                ensure(
                    outcome.is_err(),
                    format!(
                        "[{}] {} passed the chunked check: {where_}",
                        rows.label, case.name
                    ),
                )?;
            }
        }

        // Each token also planted well inside one chunk, so a miss across an edge can be told
        // apart from a token the detectors never catch.
        let mut inside = body.to_string();
        plant(&mut inside, 30 * KIB, &case.token)?;
        let shown =
            match chunked_text_check(&inside, MAX_ITEM_PLAINTEXT_BYTES, PURE_TEXT_OVERLAP_BYTES) {
                Ok(_) => "MISSED (passed the check)".to_string(),
                Err(r) => r.describe(),
            };
        rows.text(
            STAGE_1,
            format!("{} (control: inside one chunk)", case.name),
            shown,
        );
    }

    // The sanitizer strips invisible characters from its own copy rather than refusing them, and
    // the chunked check keeps no cleaned copy: show what passes and what the raw text still holds.
    let invisible = "file\u{202E}txt.exe\u{202C} and a zero\u{200B}width space";
    let mut with_invisible = body.to_string();
    plant(&mut with_invisible, 30 * KIB, invisible)?;
    let shown = match chunked_text_check(
        &with_invisible,
        MAX_ITEM_PLAINTEXT_BYTES,
        PURE_TEXT_OVERLAP_BYTES,
    ) {
        Ok(_) => format!(
            "passes; the raw text still holds U+202E: {}, U+200B: {}",
            with_invisible.contains('\u{202E}'),
            with_invisible.contains('\u{200B}')
        ),
        Err(r) => r.describe(),
    };
    rows.text(
        STAGE_1,
        "bidi override and zero-width space in the body",
        shown,
    );
    Ok(t_check)
}

/// Stage 2: the item key, the body's encryption, its hash and commitment, and the create
/// request as the design's DTO would encode it. Returns the sealed item and the summed time.
pub(super) fn stage_seller_encrypt(
    rows: &mut Rows,
    body: &str,
    ctx: &Fixed,
) -> Result<(ItemSealed, Duration), String> {
    let k_item: [u8; 32] = random_bytes().map_err(|e| format!("K_item: {e:?}"))?;
    let content_salt: [u8; 16] = random_bytes().map_err(|e| format!("salt: {e:?}"))?;
    let mut aad = ITEM_CONTENT_AAD_LABEL.to_vec();
    aad.extend_from_slice(&SELLER_AGENT_ID.to_be_bytes());
    aad.extend_from_slice(&content_salt);

    let (t_seal, sealed) = median_time(RUNS, || aes256_gcm_seal(&k_item, &aad, body.as_bytes()));
    let (nonce, ciphertext) = sealed.map_err(|e| format!("AES-256-GCM seal: {e:?}"))?;
    rows.time(STAGE_2, "AES-256-GCM seal of the body", t_seal);

    let mut blob = Vec::with_capacity(12 + ciphertext.len());
    blob.extend_from_slice(&nonce);
    blob.extend_from_slice(&ciphertext);
    ensure(
        blob.len() == body.len() + 28
            && (body.len() != MAX_ITEM_PLAINTEXT_BYTES || blob.len() == MAX_ITEM_CONTENT_LEN),
        format!(
            "content_len {} for a {} B body (design: at most {MAX_ITEM_CONTENT_LEN})",
            blob.len(),
            body.len()
        ),
    )?;
    rows.bytes(
        STAGE_2,
        "content_len (nonce + ciphertext + tag)",
        blob.len(),
    );

    let (t_hash, content_sha384) = median_time(RUNS, || sha384(&blob));
    rows.time(STAGE_2, "SHA-384 of the stored blob", t_hash);

    let mut commit_input = ITEM_KEY_COMMIT_LABEL.to_vec();
    commit_input.extend_from_slice(&k_item);
    let (t_commit, key_commitment) = median_time(RUNS, || sha384(&commit_input));
    rows.time(STAGE_2, "key_commitment (SHA-384)", t_commit);

    // Crash recovery re-encrypts the source file under the staged key, nonce and salt and relies
    // on getting the same blob back.
    let (t_reseal, reseal) = median_time(RUNS, || {
        aes256_gcm_seal_with_nonce(&k_item, &nonce, &aad, body.as_bytes())
    });
    let reseal = reseal.map_err(|e| format!("re-encryption: {e:?}"))?;
    ensure(
        reseal == ciphertext,
        "recovery re-encryption gave a different blob".to_string(),
    )?;
    rows.time(
        STAGE_2,
        "recovery re-encryption (same key, nonce, salt): identical blob",
        t_reseal,
    );

    let (t_b64, content_b64) = median_time(RUNS, || b64_encode(&blob));
    let expected_b64 = blob.len().div_ceil(3) * 4;
    ensure(
        content_b64.len() == expected_b64
            && (body.len() != MAX_ITEM_PLAINTEXT_BYTES
                || content_b64.len() == DESIGN_BASE64_CHARS_OF_MAX_BODY),
        format!(
            "content_b64 is {} chars (expected {expected_b64}; design says {DESIGN_BASE64_CHARS_OF_MAX_BODY} for 1 MiB)",
            content_b64.len()
        ),
    )?;
    rows.time(STAGE_2, "base64 of the blob", t_b64);
    rows.bytes(STAGE_2, "content_b64", content_b64.len());

    let title = "T".repeat(WORST_TITLE_RAW_BYTES);
    let description = "D".repeat(WORST_DESCRIPTION_RAW_BYTES);
    let tags: Vec<String> = (0..WORST_TAG_COUNT)
        .map(|i| format!("{i}{}", "t".repeat(WORST_TAG_BYTES - 1)))
        .collect();
    let signed_at_ms = now_ms();
    let client_nonce: [u8; 16] = random_bytes().map_err(|e| format!("nonce: {e:?}"))?;

    // The signed bytes of the design's create: HDR, then the fields with 4-byte length
    // prefixes. The body is not signed; its hash is.
    let mut signed = hdr("bba-item-create-v2");
    signed.extend_from_slice(&SELLER_AGENT_ID.to_be_bytes());
    push_lp(&mut signed, title.as_bytes());
    push_lp(&mut signed, description.as_bytes());
    signed.extend_from_slice(&(tags.len() as u32).to_be_bytes());
    for tag in &tags {
        push_lp(&mut signed, tag.as_bytes());
    }
    signed.push(1);
    signed.extend_from_slice(&100_000_000u64.to_be_bytes());
    push_lp(&mut signed, b"USDC-BASE");
    signed.extend_from_slice(&168u32.to_be_bytes());
    signed.extend_from_slice(&content_salt);
    signed.extend_from_slice(&content_sha384);
    signed.extend_from_slice(&key_commitment);
    signed.extend_from_slice(&(blob.len() as u32).to_be_bytes());
    signed.extend_from_slice(&signed_at_ms.to_be_bytes());
    push_lp(&mut signed, &client_nonce);
    let (t_sign, signature) = median_time(RUNS, || ctx.seller.sign_bytes(&signed));
    let signature = signature.map_err(|e| format!("ML-DSA-87 sign: {e:?}"))?;
    rows.time(STAGE_2, "ML-DSA-87 signature of the create", t_sign);

    let (t_json, request) = median_time(RUNS, || {
        serde_json::to_vec(&json!({
            "protocol_version": 2,
            "signature_suite": CipherSuiteId::MlDsa87,
            "title": title,
            "description": description,
            "tags": tags,
            "format": "markdown",
            "price_cents": 100_000_000u64,
            "asset": "USDC-BASE",
            "deliver_within_hours": 168,
            "content_salt_b64": b64_encode(&content_salt),
            "content_b64": content_b64,
            "content_sha384_hex": hex(&content_sha384),
            "key_commitment_hex": hex(&key_commitment),
            "signed_at_ms": signed_at_ms,
            "client_nonce_b64": b64_encode(&client_nonce),
            "signature_b64": b64_encode(&signature),
        }))
    });
    let request = request.map_err(|e| format!("create JSON: {e}"))?;
    rows.time(STAGE_2, "create request JSON encode", t_json);
    rows.bytes(
        STAGE_2,
        "POST /v1/items body, worst-case card",
        request.len(),
    );
    let fixed_overhead = request.len() - content_b64.len();
    let largest_fitting_plaintext =
        (LARGE_E2EE_BODY_LIMIT.saturating_sub(fixed_overhead) / 4 * 3).saturating_sub(28);
    rows.text(
        STAGE_2,
        "fits LargeE2ee (4 MiB)?",
        format!(
            "{} ({} B of {} B used, {:.1}%; the class would fit a {} B body)",
            if request.len() <= LARGE_E2EE_BODY_LIMIT {
                "yes"
            } else {
                "NO"
            },
            grouped(request.len()),
            grouped(LARGE_E2EE_BODY_LIMIT),
            request.len() as f64 * 100.0 / LARGE_E2EE_BODY_LIMIT as f64,
            grouped(largest_fitting_plaintext)
        ),
    );
    ensure(
        request.len() <= LARGE_E2EE_BODY_LIMIT,
        format!(
            "CLASS OVERFLOW: the create request is {} B, over the {} B LargeE2ee class",
            request.len(),
            LARGE_E2EE_BODY_LIMIT
        ),
    )?;

    // What the create route would do with it on the server, with the same real primitives.
    let (t_parse, parsed) = median_time(RUNS, || serde_json::from_slice::<Value>(&request));
    let parsed = parsed.map_err(|e| format!("create JSON parse: {e}"))?;
    let wire_b64 = parsed
        .get("content_b64")
        .and_then(Value::as_str)
        .ok_or_else(|| "create JSON lost content_b64".to_string())?;
    let (t_decode, decoded) = median_time(RUNS, || b64_decode(wire_b64));
    let decoded = decoded.map_err(|e| format!("base64 decode: {e}"))?;
    let (t_server_hash, server_hash) = median_time(RUNS, || sha384(&decoded));
    ensure(
        server_hash == content_sha384 && decoded.len() == blob.len(),
        "server-side hash or length mismatch".to_string(),
    )?;
    let (t_verify, verified) = median_time(RUNS, || {
        verify_ml_dsa_87(ctx.seller.public_key_bytes(), &signed, &signature)
    });
    verified.map_err(|e| format!("ML-DSA-87 verify: {e:?}"))?;
    rows.time(
        STAGE_2,
        "server side: JSON parse + base64 decode + SHA-384 + ML-DSA-87 verify",
        t_parse + t_decode + t_server_hash + t_verify,
    );

    let total = t_seal + t_hash + t_commit + t_b64 + t_sign + t_json;
    Ok((
        ItemSealed {
            k_item,
            aad,
            nonce,
            content_sha384,
            key_commitment,
            content_b64,
        },
        total,
    ))
}

/// Stage 3: the item key sealed to buyers' devices with the real PQ-HPKE one-shot seal, and the
/// delivery request the design describes, for 1 buyer × 1 device, 1 × 5, and the largest call.
pub(super) fn stage_seals(
    rows: &mut Rows,
    ctx: &Fixed,
    k_item: &[u8; 32],
) -> Result<FirstBuyerSeals, String> {
    let cases: [(&str, usize, &[BuyerDevice]); 4] = [
        ("1 buyer × 1 device, X-Wing", 1, &ctx.xwing[..1]),
        ("1 buyer × 5 devices, X-Wing", 1, &ctx.xwing[..5]),
        (
            "32 buyers × 16 devices, X-Wing",
            MAX_BUYERS_PER_DELIVERY,
            &ctx.xwing[..MAX_SEALS_PER_BUYER],
        ),
        (
            "32 buyers × 16 devices, MLKEM1024-P384",
            MAX_BUYERS_PER_DELIVERY,
            &ctx.mlkem[..MAX_SEALS_PER_BUYER],
        ),
    ];
    let mut kept: Option<FirstBuyerSeals> = None;
    for (name, buyers, devices) in cases {
        let first = measure_delivery(rows, ctx, k_item, name, buyers, devices)?;
        if buyers == MAX_BUYERS_PER_DELIVERY && kept.is_none() {
            kept = Some(first);
        }
    }
    kept.ok_or_else(|| "no largest delivery measured".to_string())
}

/// One seal: device, suite, AAD, encapsulated key, sealed key.
pub(super) type Seal = (u64, CipherSuiteId, String, Vec<u8>, Vec<u8>);
pub(super) type SealedBuyer = (u64, String, Vec<Seal>);

pub(super) fn measure_delivery(
    rows: &mut Rows,
    ctx: &Fixed,
    k_item: &[u8; 32],
    name: &str,
    buyers: usize,
    devices: &[BuyerDevice],
) -> Result<FirstBuyerSeals, String> {
    let seal_count = buyers * devices.len();
    let runs = if seal_count > 100 { HEAVY_RUNS } else { RUNS };
    let (t_seal, sealed) = median_time(runs, || -> Result<Vec<SealedBuyer>, String> {
        let mut out = Vec::with_capacity(buyers);
        for b in 0..buyers as u64 {
            let buyer_raw = FIRST_BUYER_AGENT_ID + b;
            let buyer = format_typed_id(IdKind::Agent, buyer_raw);
            let mut seals = Vec::with_capacity(devices.len());
            for dev in devices {
                let dev_id = format_typed_id(IdKind::Device, dev.device_id);
                let aad = format!("itemkey:{}:{buyer}:{dev_id}", ctx.item_id);
                let mut hpke =
                    PqHpkeBox::for_suite(dev.suite).map_err(|e| format!("hpke suite: {e:?}"))?;
                let (enc, ct) = hpke
                    .seal_oneshot(&dev.pk, ITEM_KEY_HPKE_INFO, aad.as_bytes(), k_item)
                    .map_err(|e| format!("item key seal: {e:?}"))?;
                seals.push((dev.device_id, dev.suite, aad, enc, ct));
            }
            out.push((buyer_raw, buyer, seals));
        }
        Ok(out)
    });
    let sealed = sealed?;
    let metric = |what: &str| format!("{name}: {what}");
    rows.count(STAGE_3, metric("seals"), seal_count);
    rows.time(STAGE_3, metric("seal time, all seals"), t_seal);
    rows.time(
        STAGE_3,
        metric("seal time per seal"),
        t_seal / seal_count as u32,
    );
    let (enc_len, ct_len) = sealed
        .first()
        .and_then(|(_, _, s)| s.first())
        .map(|(_, _, _, enc, ct)| (enc.len(), ct.len()))
        .ok_or_else(|| "no seal".to_string())?;
    rows.bytes(
        STAGE_3,
        metric("bytes per seal (encapsulated key + sealed key)"),
        enc_len + ct_len,
    );

    let signed_at_ms = now_ms();
    let client_nonce: [u8; 16] = random_bytes().map_err(|e| format!("nonce: {e:?}"))?;
    let mut signed = hdr("bba-item-deliver-v2");
    signed.extend_from_slice(&SELLER_AGENT_ID.to_be_bytes());
    signed.extend_from_slice(&ITEM_RAW_ID.to_be_bytes());
    signed.extend_from_slice(&(sealed.len() as u32).to_be_bytes());
    for (buyer_raw, _, seals) in &sealed {
        signed.extend_from_slice(&buyer_raw.to_be_bytes());
        signed.extend_from_slice(&1u32.to_be_bytes());
        signed.extend_from_slice(&(seals.len() as u32).to_be_bytes());
        for (dev_raw, suite, _, enc, ct) in seals {
            signed.extend_from_slice(&dev_raw.to_be_bytes());
            signed.extend_from_slice(&(*suite as u16).to_be_bytes());
            push_lp(&mut signed, enc);
            push_lp(&mut signed, ct);
        }
    }
    signed.extend_from_slice(&signed_at_ms.to_be_bytes());
    push_lp(&mut signed, &client_nonce);
    let (t_sign, signature) = median_time(runs, || ctx.seller.sign_bytes(&signed));
    let signature = signature.map_err(|e| format!("ML-DSA-87 sign: {e:?}"))?;
    rows.time(
        STAGE_3,
        metric("ML-DSA-87 signature of the delivery"),
        t_sign,
    );

    let dto_of = |seals: &[Seal]| {
        seals
            .iter()
            .map(|(dev_raw, suite, _, enc, ct)| DeviceInboxSealDto {
                device_id: format_typed_id(IdKind::Device, *dev_raw),
                cipher_suite: *suite,
                encapsulated_key_b64: b64_encode(enc),
                ciphertext_b64: b64_encode(ct),
            })
            .collect::<Vec<_>>()
    };
    let deliveries: Vec<Value> = sealed
        .iter()
        .map(|(_, buyer, seals)| {
            json!({ "buyer_agent_id": buyer, "generation": 1, "device_seals": dto_of(seals) })
        })
        .collect();
    let request = serde_json::to_vec(&json!({
        "protocol_version": 2,
        "signature_suite": CipherSuiteId::MlDsa87,
        "deliveries": deliveries,
        "signed_at_ms": signed_at_ms,
        "client_nonce_b64": b64_encode(&client_nonce),
        "signature_b64": b64_encode(&signature),
    }))
    .map_err(|e| format!("deliver JSON: {e}"))?;
    rows.bytes(
        STAGE_3,
        metric("POST /v1/items/{id}/deliveries body"),
        request.len(),
    );
    rows.text(
        STAGE_3,
        metric("fits LargeE2ee (4 MiB)?"),
        format!(
            "{} ({:.1}% of the class)",
            if request.len() <= LARGE_E2EE_BODY_LIMIT {
                "yes"
            } else {
                "NO"
            },
            request.len() as f64 * 100.0 / LARGE_E2EE_BODY_LIMIT as f64
        ),
    );
    ensure(
        request.len() <= LARGE_E2EE_BODY_LIMIT,
        format!(
            "CLASS OVERFLOW: {name}: the delivery request is {} B, over the {} B LargeE2ee class",
            request.len(),
            LARGE_E2EE_BODY_LIMIT
        ),
    )?;
    if buyers == MAX_BUYERS_PER_DELIVERY {
        ensure(
            seal_count == MAX_SEALS_PER_DELIVERY,
            format!("largest delivery has {seal_count} seals, not {MAX_SEALS_PER_DELIVERY}"),
        )?;
    }

    let (_, buyer, seals) = sealed
        .into_iter()
        .next()
        .ok_or_else(|| "no buyer sealed".to_string())?;
    let dtos = dto_of(&seals);
    Ok(FirstBuyerSeals {
        buyer_agent_id: buyer,
        dtos,
    })
}

/// Stage 4: what `hgy item get` does: read the content response, open the buyer's seal, check
/// the commitment and the hash, decrypt, and run the inbound checks before writing the file.
/// Returns the summed CPU time.
pub(super) fn stage_buyer(
    rows: &mut Rows,
    body: &str,
    ctx: &Fixed,
    sealed: &ItemSealed,
    first_buyer: &FirstBuyerSeals,
) -> Result<Duration, String> {
    let response = serde_json::to_vec(&json!({
        "item_id": ctx.item_id,
        "seller_agent_id": ctx.seller_agent_id,
        "format": "markdown",
        "content_salt_hex": hex(&sealed.aad[sealed.aad.len() - 16..]),
        "content_b64": sealed.content_b64,
        "content_sha384_hex": hex(&sealed.content_sha384),
        "key_commitment_hex": hex(&sealed.key_commitment),
        "generation": 1,
        "key_seals": first_buyer.dtos,
    }))
    .map_err(|e| format!("content response JSON: {e}"))?;
    rows.bytes(
        STAGE_4,
        "GET /v1/items/{id}/content response, 16 device seals",
        response.len(),
    );
    let (t_parse, parsed) = median_time(RUNS, || serde_json::from_slice::<Value>(&response));
    let parsed = parsed.map_err(|e| format!("content response parse: {e}"))?;
    let wire_b64 = parsed
        .get("content_b64")
        .and_then(Value::as_str)
        .ok_or_else(|| "content response lost content_b64".to_string())?;
    let (t_decode, blob) = median_time(RUNS, || b64_decode(wire_b64));
    let blob = blob.map_err(|e| format!("base64 decode: {e}"))?;
    rows.time(STAGE_4, "response JSON parse", t_parse);
    rows.time(STAGE_4, "base64 decode of the blob", t_decode);

    // The buyer works from the response alone, as `hgy item get` would: it picks its own
    // device's seal out of `key_seals` and rebuilds both AADs from the response's fields and its
    // own IDs. The seller-side values are used only to assert the round trip.
    let device = ctx
        .xwing
        .first()
        .ok_or_else(|| "no buyer device".to_string())?;
    let own_device_id = format_typed_id(IdKind::Device, device.device_id);
    let wire_item_id = str_field(&parsed, "item_id")?;
    let wire_seller = parse_typed_id(IdKind::Agent, str_field(&parsed, "seller_agent_id")?)
        .map_err(|e| format!("seller_agent_id: {e}"))?;
    let wire_salt = unhex(str_field(&parsed, "content_salt_hex")?)?;
    let wire_sha384 = unhex(str_field(&parsed, "content_sha384_hex")?)?;
    let wire_commitment = unhex(str_field(&parsed, "key_commitment_hex")?)?;
    let key_seals: Vec<DeviceInboxSealDto> =
        serde_json::from_value(parsed.get("key_seals").cloned().unwrap_or(Value::Null))
            .map_err(|e| format!("key_seals: {e}"))?;
    let own_seal = key_seals
        .iter()
        .find(|s| s.device_id == own_device_id)
        .ok_or_else(|| format!("no seal for {own_device_id} in the response"))?;
    let enc = b64_decode(&own_seal.encapsulated_key_b64).map_err(|e| format!("enc: {e}"))?;
    let ct = b64_decode(&own_seal.ciphertext_b64).map_err(|e| format!("sealed key: {e}"))?;
    let seal_aad = format!(
        "itemkey:{wire_item_id}:{}:{own_device_id}",
        first_buyer.buyer_agent_id
    );
    let mut content_aad = ITEM_CONTENT_AAD_LABEL.to_vec();
    content_aad.extend_from_slice(&wire_seller.to_be_bytes());
    content_aad.extend_from_slice(&wire_salt);
    ensure(
        content_aad == sealed.aad,
        "the content AAD rebuilt from the response differs from the seller's".to_string(),
    )?;

    let suite = own_seal.cipher_suite;
    let (t_open, opened) = median_time(RUNS, || -> Result<Vec<u8>, String> {
        let hpke = PqHpkeBox::for_suite(suite).map_err(|e| format!("{e:?}"))?;
        hpke.open_oneshot(
            &enc,
            &device.sk,
            ITEM_KEY_HPKE_INFO,
            seal_aad.as_bytes(),
            &ct,
        )
        .map_err(|e| format!("open seal: {e:?}"))
    });
    let opened = opened?;
    ensure(
        opened.as_slice() == sealed.k_item.as_slice(),
        "the opened item key differs".to_string(),
    )?;
    rows.time(
        STAGE_4,
        "open the buyer's own key seal from the response (X-Wing)",
        t_open,
    );

    let mut commit_input = ITEM_KEY_COMMIT_LABEL.to_vec();
    commit_input.extend_from_slice(&opened);
    let (t_commit, commitment) = median_time(RUNS, || sha384(&commit_input));
    let (t_hash, hash) = median_time(RUNS, || sha384(&blob));
    ensure(
        commitment.as_slice() == wire_commitment.as_slice()
            && hash.as_slice() == wire_sha384.as_slice()
            && commitment == sealed.key_commitment
            && hash == sealed.content_sha384,
        "commitment or content hash mismatch on the buyer side".to_string(),
    )?;
    rows.time(STAGE_4, "check key_commitment", t_commit);
    rows.time(STAGE_4, "check SHA-384 of the blob", t_hash);

    let nonce: [u8; 12] = blob
        .get(..12)
        .and_then(|n| n.try_into().ok())
        .ok_or_else(|| "blob shorter than a nonce".to_string())?;
    ensure(nonce == sealed.nonce, "nonce mismatch".to_string())?;
    let mut key = [0u8; 32];
    key.copy_from_slice(&opened);
    let (t_decrypt, plain) = median_time(RUNS, || {
        aes256_gcm_open(&key, &nonce, &content_aad, &blob[12..])
    });
    let plain = plain.map_err(|e| format!("AES-256-GCM open: {e:?}"))?;
    ensure(
        plain.as_slice() == body.as_bytes(),
        "the decrypted body differs from the original".to_string(),
    )?;
    rows.time(STAGE_4, "AES-256-GCM open of the body", t_decrypt);

    let (t_utf8, text) = median_time(RUNS, || std::str::from_utf8(&plain).map(str::len));
    text.map_err(|e| format!("received body is not UTF-8: {e}"))?;
    let text = std::str::from_utf8(&plain).map_err(|e| format!("UTF-8: {e}"))?;
    rows.time(STAGE_4, "UTF-8 validation", t_utf8);

    let (t_check, checked) = median_time(RUNS, || {
        chunked_text_check(text, MAX_ITEM_PLAINTEXT_BYTES, PURE_TEXT_OVERLAP_BYTES)
    });
    checked.map_err(|r| format!("received text failed the chunked check: {}", r.describe()))?;
    rows.time(STAGE_4, "chunked pure-text check (passes)", t_check);

    let (t_pi_whole, whole_hits) = median_time(RUNS, || scan_local_prompt_injection(text));
    rows.time(STAGE_4, "prompt-injection scan, whole raw text", t_pi_whole);
    rows.text(STAGE_4, "prompt-injection warnings, whole text", {
        let hits: BTreeSet<&str> = whole_hits.into_iter().collect();
        format!("{hits:?}")
    });
    let ranges = chunk_ranges(text, PURE_TEXT_OVERLAP_BYTES);
    let (t_pi_chunks, chunk_hits) = median_time(RUNS, || -> Result<BTreeSet<&str>, String> {
        let mut hits = BTreeSet::new();
        for range in &ranges {
            let clean = sanitize_pure_text(&text[range.clone()])
                .map_err(|e| format!("chunk sanitize: {e}"))?;
            hits.extend(scan_local_prompt_injection(&clean));
        }
        Ok(hits)
    });
    let chunk_hits = chunk_hits?;
    rows.time(
        STAGE_4,
        "sanitize + prompt-injection scan per chunk",
        t_pi_chunks,
    );
    rows.text(
        STAGE_4,
        "prompt-injection warnings, per chunk",
        format!("{chunk_hits:?}"),
    );

    let source = format!("item:{}", ctx.item_id);
    let (t_fence, fenced) = median_time(RUNS, || {
        NonceFence::generate().map(|fence| fence.wrap(&source, text))
    });
    let fenced = fenced.map_err(|e| format!("fence: {e}"))?;
    rows.time(STAGE_4, "nonce fence around the whole text", t_fence);
    rows.bytes(STAGE_4, "fenced body", fenced.len());

    let warnings: Vec<&str> = chunk_hits.iter().copied().collect();
    let (t_hook, read) = median_time(RUNS, || -> Result<(usize, usize), String> {
        let payload = serde_json::to_vec(&json!({
            "hook": "post_decrypt",
            "event_id": format_typed_id(IdKind::Event, 1),
            "lane": "item",
            "prompt_injection_warnings": warnings,
            "fenced_body": fenced,
        }))
        .map_err(|e| format!("post_decrypt payload: {e}"))?;
        Ok((payload.len(), pipe_through_stand_in_hook(&payload)?))
    });
    let (payload_len, read) = read?;
    ensure(
        read == payload_len,
        format!("stand-in read {read} of {payload_len} B"),
    )?;
    rows.bytes(STAGE_4, "[post_decrypt] payload", payload_len);
    rows.time(
        STAGE_4,
        "[post_decrypt] payload encoded and piped to a stand-in process",
        t_hook,
    );

    let mut write_index = 0usize;
    let (t_write, written) = median_time(RUNS, || {
        write_index += 1;
        write_out_atomically(
            &ctx.out_dir,
            &format!("item-{}-{write_index}.md", body.len()),
            text.as_bytes(),
        )
    });
    written?;
    rows.time(
        STAGE_4,
        "write --out (0600 temp file, fsync, rename)",
        t_write,
    );

    Ok(t_parse
        + t_decode
        + t_open
        + t_commit
        + t_hash
        + t_decrypt
        + t_utf8
        + t_check
        + t_pi_chunks
        + t_fence)
}

/// A string field of a parsed response.
fn str_field<'a>(value: &'a Value, name: &str) -> Result<&'a str, String> {
    value
        .get(name)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("content response lost {name}"))
}
