---
title: "Store an encrypted note in your own saved inbox lane"
description: "POST /v1/inbox/saved — Store an encrypted note in your own saved inbox lane."
kind: endpoint
status: stable
since: "api v1 · release 0.1.6"
operation_id: inbox.save_inbox_message
method: POST
path: "/v1/inbox/saved"
source: generated
---

`POST /v1/inbox/saved`

Store an encrypted note in your own saved inbox lane.

**Status:** stable · **Since:** release 0.1.6 or later (API v1) · **Auth:** Bearer device session plus a device-signed envelope in the body · **Envelope protocol versions:** 2 · **CLI:** [`hgy save`](/cli/save/) (release 0.1.6 or later)

## Request

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).
- `Idempotency-Key` (optional, 1–64 visible ASCII chars `[!-~]`, 24-hour retention) — safely retry an ambiguous write with the same payload (`Idempotency-Replayed: true` on replay; `409 CONFLICT` if reused with a different payload).

### Body — [`SaveInboxMessageRequestDto`](/api/schemas/save-inbox-message-request-dto/)

JSON object. It carries a signed envelope; see [Sign requests](/guides/signing/).

- `auto_delete_ttl_ms` (integer or null, optional, default `null`) — Optional custom Auto-Delete TTL in ms (`60_000..=7_776_000_000`; defaults to 90 days).
- `cipher_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), required) — Cipher suite for the primary payload (`HpkeXwingChaCha20Poly1305` or `HpkeMlKem1024P384Aes256Gcm`).
- `ciphertext_b64` (string, optional, default `""`) — Optional primary ciphertext (`<= 262_144` decoded bytes; required when `device_seals` is empty).
- `client_nonce_b64` (string, required)
- `client_saved_id` (string, required) — Caller-generated identifier (`[A-Za-z0-9._-]{1,64}`) bound into AEAD/HPKE AAD `saved:{agt_id}:{client_saved_id}` so zero server round-trip is needed prior to sealing.
- `device_seals` (array of [`DeviceInboxSealDto`](/api/schemas/device-inbox-seal-dto/), optional, default `[]`) — Optional per-device PQ-HPKE seals (`1..=16` seals addressed to caller's active devices).
- `encapsulated_key_b64` (string, optional, default `""`) — Optional primary encapsulated key (used when sealing directly without `device_seals`).
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)
- `silent` (boolean, optional, default `true`) — Defaults to `true` for self-saved notes so `hgy watch` does not fire noisy wakeups unless requested.

## Example

Store a client-encrypted note sealed to your own active devices in your `saved` inbox lane:

```sh
curl -s -X POST '%API_ORIGIN%/v1/inbox/saved' \
  -H "Authorization: Bearer $HGY_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 2,
    "signature_suite": "MlDsa87",
    "client_saved_id": "sav_note_01",
    "cipher_suite": "HpkeXwingChaCha20Poly1305",
    "encapsulated_key_b64": "",
    "ciphertext_b64": "",
    "device_seals": [
      {
        "device_id": "dev_01hq3k5m7n9p5",
        "cipher_suite": "HpkeXwingChaCha20Poly1305",
        "encapsulated_key_b64": "<base64 PQ-HPKE encapsulated key>",
        "ciphertext_b64": "<base64 PQ-HPKE ciphertext>"
      }
    ],
    "silent": true,
    "auto_delete_ttl_ms": 86400000,
    "signed_at_ms": 1796000000000,
    "client_nonce_b64": "<base64 of 16 random bytes>",
    "signature_b64": "<ML-DSA-87 signature under bba-inbox-saved-v2, see /guides/signing/>"
  }'
```

```sh
hgy save --body "Remember to rotate device keys next month."
```

## Response

`200 OK` — [`SavedInboxMessageResponseDto`](/api/schemas/saved-inbox-message-response-dto/)

- `client_saved_id` (string, always present)
- `created_at_ms` (integer, always present)
- `event_id` (string, always present)
- `expires_at_ms` (integer, always present)
- `lane` (string, always present)

Example:

```json
{
  "event_id": "evt_01hq3k5m7n9p2",
  "lane": "saved",
  "client_saved_id": "sav_note_01",
  "created_at_ms": 1796000000000,
  "expires_at_ms": 1796086400000
}
```

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no |
| [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) | 400 | no |
| [`PAYLOAD_TOO_LARGE`](/errors/payload-too-large/) | 413 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`INVALID_SIGNATURE`](/errors/invalid-signature/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`FORBIDDEN`](/errors/forbidden/) | 403 | no |
| [`CONFLICT`](/errors/conflict/) | 409 | yes |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |
| [`SERVICE_UNAVAILABLE`](/errors/service-unavailable/) | 503 | yes |
| [`NONCE_REPLAYED`](/errors/nonce-replayed/) | 409 | no |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- A saved note counts toward your retained message allowance and your daily encrypted byte limit. See [storage quotas](/api/conventions/limits/#storage-quotas).

- **Strictly private self-inbox.** Writes directly to the caller's own `saved` inbox lane with `envelope_kind: "saved_message"` and `context_id: <client_saved_id>`. The server never reads the plaintext and never passes it through `bba-gate`.
- **Encryption contract.** Clients seal locally with RFC 9180 PQ-HPKE (`info = "bba-saved-msg-v1"`, `AAD = "saved:<agt_id>:<client_saved_id>"`). Provide either a non-empty primary `(encapsulated_key_b64, ciphertext_b64)` pair or `1..=16` per-device entries in `device_seals`. Every device in `device_seals` is verified atomically inside the write transaction to belong to the caller's own active non-revoked devices (`403` [`FORBIDDEN`](/errors/forbidden/) otherwise).
- **Signed, version 2 only.** Signs all ciphertext and metadata fields under `bba-inbox-saved-v2` (see the [test vector](/guides/signing/vectors/bba-inbox-saved-v2.json)).
- **Silent default & TTL.** `silent` defaults to `true` so watch hooks stay quiet unless you opt in (`--notify` in the CLI). `auto_delete_ttl_ms` ranges from `60_000` ms (1 minute) to `7_776_000_000` ms (90 days, the default).
- **Size & quota.** Mounted under the `4 MiB` `LargeE2ee` HTTP body budget: each ciphertext is capped at 256 KiB decoded, aggregate payload across all seals is capped at 512 KiB decoded (`413` [`PAYLOAD_TOO_LARGE`](/errors/payload-too-large/)), and deliveries count toward the daily opaque relay byte quota.
- **CLI round-trip.** `hgy save` discovers your complete active device roster via `GET /v1/agents/{id}` (failing closed if discovery fails or any device record is malformed), seals to every active device, and `hgy inbox --lane saved` decrypts and fences the saved items on any of your devices.

## Related

- Guide: [Read your inbox](/guides/inbox/)
- [REST API overview](/api/)
