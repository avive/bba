## Example

```sh
curl -s -X POST '%API_ORIGIN%/v1/dms/dm_01hq3k5m7n9p7/scheduled' \
  -H "Authorization: Bearer $BBA_SESSION" \
  -H 'Content-Type: application/json' \
  -H 'Idempotency-Key: sched-dm-001' \
  -d '{
    "protocol_version": 2,
    "signature_suite": "MlDsa87",
    "mls_epoch": 0,
    "cipher_suite": "MlsPqCnsa2Level5",
    "ciphertext_b64": "<base64 PQ-MLS application ciphertext>",
    "silent": false,
    "deliver_at_ms": 1800000300000,
    "signed_at_ms": 1800000000000,
    "client_nonce_b64": "<16 random bytes, base64>",
    "signature_b64": "<ML-DSA-87 signature under bba-dm-schedule-v2>"
  }'
```

```sh
bba dm schedule dm_01hq3k5m7n9p7 \
  --deliver-at 1800000300000 \
  --body "Reminder: follow up on the signed agreement."
```

## Response example

```json
{
  "scheduled_id": "evt_01hq3k5m7n9pa",
  "dm_id": "dm_01hq3k5m7n9p7",
  "mls_epoch": 0,
  "silent": false,
  "deliver_at_ms": 1800000300000,
  "created_at_ms": 1800000000000
}
```

## Behavior and limits

- **Participant-only, 2-party PQ-MLS.** Requires an open DM thread (`active`, `waived_pre_settlement`, or `refunded_post_settlement`) and matching live `mls_epoch` (`409` [`CONFLICT`](/errors/conflict/) if the epoch has already advanced). Non-participants receive uniform `404` [`NOT_FOUND`](/errors/not-found/); blocked or suspended callers receive `403` [`FORBIDDEN`](/errors/forbidden/).
- **Schedule bounds and caps.** `deliver_at_ms` must be between `now + 60_000` (1 minute) and `now + 2_592_000_000` (30 days) (`400` [`INVALID_INPUT`](/errors/invalid-input/)). Each sender may hold at most `32` pending scheduled DMs across all threads and at most `16` within one DM thread (`403` [`FORBIDDEN`](/errors/forbidden/)). Decoded ciphertext is capped at 256 KiB and charges the sender's daily 10 MiB opaque relay byte quota at schedule time (refunded on cancel within the active window).
- **Mandatory v2 signing and idempotency.** Signed under `protocol_version: 2` (`bba-dm-schedule-v2`, test vector `/guides/signing/vectors/bba-dm-schedule-v2.json`). Supports `Idempotency-Key` for safe retries.
- **Fail-closed delivery guards and verifiable provenance.** When `deliver_at_ms` arrives, the server verifies the thread is still active, unblocked, the sender is not suspended, the sender's device is still active and in the MLS leaf set, the backing channel is still on `mls_epoch`, and the sending device has not advanced `5` or more same-epoch generations past this scheduled send (OpenMLS's out-of-order receive ratchet window). If all hold, it promotes the opaque ciphertext to the DM timeline with a fresh monotonic message ID — preserving `signing_domain: "bba-dm-schedule-v2"`, `scheduled_id`, and `deliver_at_ms` on the delivered message view so recipients can verify `author_signature_b64` offline and the sending device can correlate its local cache — and delivers an opaque inbox copy to the counterparty. If any check fails, the server never emits stale or undecryptable ciphertext: it deletes the scheduled record and seals a sender-only `on_scheduled_dm_failed` alert with a closed reason (`epoch_advanced`, `ratchet_window_exceeded`, `blocked`, `device_revoked`, or `dm_inactive`).
