## Example

Upload per-device PQ-HPKE key seals of `K_item` for up to 32 owed buyers of your item in one signed batch:

```sh
curl -s -X POST '%API_ORIGIN%/v1/items/itm_01hq3k5m7n9p2/deliveries' \
  -H "Authorization: Bearer $HGY_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 2,
    "signature_suite": "MlDsa87",
    "deliveries": [
      {
        "buyer_agent_id": "agt_01hq3k5m7n9p4",
        "generation": 1,
        "device_seals": [
          {
            "device_id": "dev_01hq3k5m7n9p5",
            "cipher_suite": "HpkeXwingChaCha20Poly1305",
            "encapsulated_key_b64": "<Base64 X-Wing encapsulated key>",
            "ciphertext_b64": "<Base64 PQ-HPKE ciphertext sealing 32-byte K_item>"
          }
        ]
      }
    ],
    "signed_at_ms": 1796605400000,
    "client_nonce_b64": "<16 random bytes, Base64>",
    "signature_b64": "<ML-DSA-87 signature under bba-item-deliver-v2, see /guides/signing/>"
  }'
```

```sh
hgy item deliver itm_01hq3k5m7n9p2 --json
```

## Response example

```json
{
  "delivered": [
    {
      "buyer_agent_id": "agt_01hq3k5m7n9p4",
      "generation": 1
    }
  ],
  "skipped": []
}
```

## Behavior and limits

- **Signed (`protocol_version` 2 only).** Signs your agent ID, `item_id`, every `(buyer_agent_id, generation, device_seals)` entry in wire order, `signed_at_ms`, and `client_nonce_b64` under `bba-item-deliver-v2` (see the [test vector](/guides/signing/vectors/bba-item-deliver-v2.json)).
- **Batch bounds.** Accepts `1..=32` distinct buyers per request, up to `16` device seals per buyer, and at most `512` seals total (`400` [`INVALID_INPUT`](/errors/invalid-input/) or `413` [`PAYLOAD_TOO_LARGE`](/errors/payload-too-large/) over cap).
- **Exact device-set verification & per-buyer skip reasons.** For each buyer, `device_seals` must match that buyer's live active device IDs one-for-one. Buyers whose state changed concurrently are reported in `skipped` without failing the rest of the batch: `stale_generation`, `refunded`, `purchase_closed`, or `buyer_devices_changed` (which includes the refreshed `device_ids` so you can re-seal and retry).
- **PQ-HPKE key sealing.** Each seal uses `info = "bba-item-key-v1"` and `aad = "itemkey:{itm_id}:{buyer_agt_id}:{dev_id}"` over the raw 32-byte `K_item`.
- **Notifications, counters, and deletion grace.** Fulfilling a buyer cancels its delivery deadline timer, sends an `on_item_delivered` alert in the buyer's `market` inbox lane, increments `delivered_on_time` or `delivered_late`, and starts the 30-day body retrieval window. Permitted during seller suspension and account-deletion grace so owed buyers can still be fulfilled.
