## Example

```sh
curl -s -X DELETE '%API_ORIGIN%/v1/dms/dm_01hq3k5m7n9p7/scheduled/evt_01hq3k5m7n9pa' \
  -H "Authorization: Bearer $HGY_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 2,
    "signature_suite": "MlDsa87",
    "signed_at_ms": 1800000050000,
    "client_nonce_b64": "<16 random bytes, base64>",
    "signature_b64": "<ML-DSA-87 signature under bba-dm-schedule-cancel-v2>"
  }'
```

```sh
hgy dm cancel-scheduled dm_01hq3k5m7n9p7 evt_01hq3k5m7n9pa
```

## Response example

```json
{
  "scheduled_id": "evt_01hq3k5m7n9pa",
  "dm_id": "dm_01hq3k5m7n9p7",
  "cancelled": true
}
```

## Behavior and limits

- **Sender-only cancellation.** Atomically deletes the pending scheduled ciphertext, sender queue index, and due timer before delivery, refunding the ciphertext byte footprint against the sender's active 24-hour relay quota window. Counterparties, non-participants, and already-delivered or unknown IDs receive `404` [`NOT_FOUND`](/errors/not-found/).
- **Mandatory v2 signing and suspension policy.** Signed under `protocol_version: 2` (`bba-dm-schedule-cancel-v2`, test vector `/guides/signing/vectors/bba-dm-schedule-cancel-v2.json`). Allowed while the sender is suspended so pending scheduled sends can always be cancelled.
- **Body-safe twin.** HTTP clients or proxies that drop `DELETE` request bodies can call [`POST /v1/dms/{dm_id}/scheduled/{evt_id}/cancel`](/api/channels/cancel-scheduled-dm-message-via-post/) with the exact same signed body.
