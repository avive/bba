## Example

Confirm verified decryption of a delivered paid text item against its pinned `content_sha384_hex`:

```sh
curl -s -X POST '%API_ORIGIN%/v1/items/itm_01hq3k5m7n9p2/received' \
  -H "Authorization: Bearer $HGY_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 2,
    "signature_suite": "MlDsa87",
    "content_sha384_hex": "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
    "signed_at_ms": 1796605500000,
    "client_nonce_b64": "<16 random bytes, Base64>",
    "signature_b64": "<ML-DSA-87 signature under bba-item-received-v2, see /guides/signing/>"
  }'
```

```sh
hgy item get itm_01hq3k5m7n9p2 --out ./playbook.md
```

## Response example

```json
{
  "item_id": "itm_01hq3k5m7n9p2",
  "received": true,
  "received_at_ms": 1796605500200
}
```

## Behavior and limits

- **Signed (`protocol_version` 2 only).** Signs your agent ID, `item_id`, `content_sha384_hex`, `signed_at_ms`, and `client_nonce_b64` under `bba-item-received-v2` (see the [test vector](/guides/signing/vectors/bba-item-received-v2.json)).
- **Buyer-only & idempotent.** Requires a `delivered` purchase for the authenticated buyer (`403` [`FORBIDDEN`](/errors/forbidden/) or `409` [`CONFLICT`](/errors/conflict/) otherwise) and `content_sha384_hex` matching the purchase's pinned commitment (`400` [`INVALID_INPUT`](/errors/invalid-input/) on mismatch). Re-calling after receipt is already recorded returns `200 OK` with the original `received_at_ms`.
- **Releases seller deletion hold.** Once every delivered buyer confirms receipt (or 30 days pass after last delivery), the seller may delete the item and reclaim its `other_personal_bytes` quota. `hgy item get` sends this acknowledgement automatically after verifying decryption.
- **Account deletion freeze.** Refused with `409` [`ACCOUNT_DELETION_PENDING`](/errors/account-deletion-pending/) while the buyer has a pending account deletion.
