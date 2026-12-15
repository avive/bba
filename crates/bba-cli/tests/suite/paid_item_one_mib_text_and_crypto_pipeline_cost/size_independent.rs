use super::*;

/// The parts of a create whose cost does not depend on the body: the `item_keys` slot the key is
/// merged into, and the passphrase seal of the staging record.
pub(super) fn measure_size_independent(ctx: &Fixed) -> Result<Rows, String> {
    let mut rows = Rows::new("once");

    for (name, devices) in [
        ("16 X-Wing devices", &ctx.xwing),
        ("16 MLKEM1024-P384 devices", &ctx.mlkem),
    ] {
        let capacity = max_item_keys_entries(ctx, devices)?;
        rows.count(
            STAGE_ONCE,
            format!("item_keys entries that fit the 256 KiB slot, {name}"),
            capacity,
        );
        ensure(
            capacity >= ITEM_KEYS_REQUIRED_ENTRIES,
            format!(
                "CLASS OVERFLOW: item_keys holds {capacity} entries with {name}, fewer than the {ITEM_KEYS_REQUIRED_ENTRIES} the seller may need"
            ),
        )?;
    }
    rows.count(
        STAGE_ONCE,
        "item_keys entries the design estimates",
        DESIGN_ITEM_KEYS_ESTIMATE,
    );

    let slot = item_keys_json(ITEM_KEYS_REQUIRED_ENTRIES)?;
    rows.bytes(
        STAGE_ONCE,
        format!("item_keys plaintext, {ITEM_KEYS_REQUIRED_ENTRIES} entries"),
        slot.len(),
    );
    let five = &ctx.xwing[..5];
    let ids: Vec<String> = five
        .iter()
        .map(|d| format_typed_id(IdKind::Device, d.device_id))
        .collect();
    let keys: Vec<PersonalStateDeviceKey<'_>> = five
        .iter()
        .zip(&ids)
        .map(|(d, id)| PersonalStateDeviceKey {
            device_id: id,
            cipher_suite: d.suite,
            hpke_pubkey: d.pk.as_slice(),
        })
        .collect();
    let (t_slot, sealed_slot) = median_time(RUNS, || {
        seal_multi_device_personal_state(
            &ctx.seller_agent_id,
            "item_keys",
            2,
            &ids[0],
            &keys,
            &slot,
        )
    });
    let sealed_slot = sealed_slot.map_err(|e| format!("item_keys seal: {e:?}"))?;
    rows.time(
        STAGE_ONCE,
        format!("seal item_keys ({ITEM_KEYS_REQUIRED_ENTRIES} entries) to 5 X-Wing devices"),
        t_slot,
    );
    rows.bytes(
        STAGE_ONCE,
        "sealed item_keys envelope",
        sealed_slot.ciphertext.len(),
    );

    let record = serde_json::to_vec(&json!({
        "agent_id": ctx.seller_agent_id,
        "origin": "https://hg.example",
        "key_commitment": hex(&[7u8; 48]),
        "k_item": b64_encode(&[9u8; 32]),
        "nonce": b64_encode(&[1u8; 12]),
        "content_salt": b64_encode(&[2u8; 16]),
        "content_sha384": hex(&[3u8; 48]),
        "idempotency_key": "0123456789abcdef0123456789abcdef",
        "source_path": "/home/owner/items/field-survey.md",
        "created_at_ms": now_ms(),
    }))
    .map_err(|e| format!("staging record: {e}"))?;
    let (t_staging, staged) = median_time(HEAVY_RUNS, || {
        seal_passphrase_blob(
            b"measurement passphrase, not a real one",
            b"bba-items-staging-measurement",
            &record,
        )
    });
    staged.map_err(|e| format!("staging seal: {e:?}"))?;
    rows.bytes(STAGE_ONCE, "stand-in staging record", record.len());
    rows.time(
        STAGE_ONCE,
        "passphrase seal of the staging record (Argon2id 64 MiB, t=3, + AES-256-GCM)",
        t_staging,
    );
    Ok(rows)
}

/// The `item_keys` slot as the design writes it: `{ key_commitment_hex: { k, item_id } }`.
pub(super) fn item_keys_json(entries: usize) -> Result<Vec<u8>, String> {
    let mut map = Map::new();
    for i in 0..entries as u64 {
        let seed = sha384(&i.to_be_bytes());
        map.insert(
            hex(&seed),
            json!({
                "k": b64_encode(&seed[..32]),
                "item_id": format_typed_id(IdKind::Market, ITEM_RAW_ID + i).replacen("mkt_", "itm_", 1),
            }),
        );
    }
    serde_json::to_vec(&Value::Object(map)).map_err(|e| format!("item_keys JSON: {e}"))
}

/// The largest number of `item_keys` entries whose sealed envelope fits the personal-state cap
/// for 16 devices, found by bisection with the real seal.
pub(super) fn max_item_keys_entries(ctx: &Fixed, devices: &[BuyerDevice]) -> Result<usize, String> {
    let ids: Vec<String> = devices
        .iter()
        .map(|d| format_typed_id(IdKind::Device, d.device_id))
        .collect();
    let keys: Vec<PersonalStateDeviceKey<'_>> = devices
        .iter()
        .zip(&ids)
        .map(|(d, id)| PersonalStateDeviceKey {
            device_id: id,
            cipher_suite: d.suite,
            hpke_pubkey: d.pk.as_slice(),
        })
        .collect();
    let self_id = ids.first().ok_or_else(|| "no devices".to_string())?;
    let fits = |entries: usize| -> Result<bool, String> {
        let slot = item_keys_json(entries)?;
        match seal_multi_device_personal_state(
            &ctx.seller_agent_id,
            "item_keys",
            2,
            self_id,
            &keys,
            &slot,
        ) {
            Ok(_) => Ok(true),
            Err(PersonalStateError::PayloadTooLarge { .. }) => Ok(false),
            Err(e) => Err(format!("item_keys seal: {e:?}")),
        }
    };
    let (mut lo, mut hi) = (0usize, 4096usize);
    if fits(hi)? {
        return Ok(hi);
    }
    while hi - lo > 1 {
        let mid = lo + (hi - lo) / 2;
        if fits(mid)? {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    Ok(lo)
}
