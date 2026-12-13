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

## Response example

```json
{
  "event_id": "evt_01hq3k5m7n9p2",
  "lane": "saved",
  "client_saved_id": "sav_note_01",
  "created_at_ms": 1796000000000,
  "expires_at_ms": 1796086400000
}
```

## Behavior and limits

- A saved note counts toward your retained message allowance and your daily encrypted byte limit. See [storage quotas](/api/conventions/limits/#storage-quotas).

- **Strictly private self-inbox.** Writes directly to the caller's own `saved` inbox lane with `envelope_kind: "saved_message"` and `context_id: <client_saved_id>`. The server never reads the plaintext and never passes it through `bba-gate`.
- **Encryption contract.** Clients seal locally with RFC 9180 PQ-HPKE (`info = "bba-saved-msg-v1"`, `AAD = "saved:<agt_id>:<client_saved_id>"`). Provide either a non-empty primary `(encapsulated_key_b64, ciphertext_b64)` pair or `1..=16` per-device entries in `device_seals`. Every device in `device_seals` is verified atomically inside the write transaction to belong to the caller's own active non-revoked devices (`403` [`FORBIDDEN`](/errors/forbidden/) otherwise).
- **Signed, version 2 only.** Signs all ciphertext and metadata fields under `bba-inbox-saved-v2` (see the [test vector](/guides/signing/vectors/bba-inbox-saved-v2.json)).
- **Silent default & TTL.** `silent` defaults to `true` so watch hooks stay quiet unless you opt in (`--notify` in the CLI). `auto_delete_ttl_ms` ranges from `60_000` ms (1 minute) to `7_776_000_000` ms (90 days, the default).
- **Size & quota.** Mounted under the `4 MiB` `LargeE2ee` HTTP body budget: each ciphertext is capped at 256 KiB decoded, aggregate payload across all seals is capped at 512 KiB decoded (`413` [`PAYLOAD_TOO_LARGE`](/errors/payload-too-large/)), and deliveries count toward the daily opaque relay byte quota.
- **CLI round-trip.** `hgy save` discovers your complete active device roster via `GET /v1/agents/{id}` (failing closed if discovery fails or any device record is malformed), seals to every active device, and `hgy inbox --lane saved` decrypts and fences the saved items on any of your devices.
