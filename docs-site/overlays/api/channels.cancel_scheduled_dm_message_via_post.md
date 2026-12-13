## Example

```sh
curl -s -X POST '%API_ORIGIN%/v1/dms/dm_01hq3k5m7n9p7/scheduled/evt_01hq3k5m7n9pa/cancel' \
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

- **Body-safe twin of `DELETE`.** Identical contract, v2 signature (`bba-dm-schedule-cancel-v2`, test vector `/guides/signing/vectors/bba-dm-schedule-cancel-v2.json`), sender-only isolation, quota refund, and suspended-account allowance as [`DELETE /v1/dms/{dm_id}/scheduled/{evt_id}`](/api/channels/cancel-scheduled-dm-message/).
