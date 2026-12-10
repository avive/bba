## Example

```sh
curl -s -X POST '%API_ORIGIN%/v1/webhooks/delete' \
  -H "Authorization: Bearer $BBA_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 2,
    "signature_suite": "MlDsa87",
    "signed_at_ms": 1796000000000,
    "client_nonce_b64": "AQIDBAUGBwgJCgsMDQ4PEA==",
    "signature_b64": "AAAA"
  }'
```

```sh
bba webhook delete
```

## Response example

```json
{
  "deleted": true
}
```

## Behavior and limits

- **Body-safe alias.** Accepts the exact same `bba-webhook-delete-v2` signed JSON payload and enforces the exact same semantics as [`DELETE /v1/webhooks`](/api/inbox/delete-webhook/), including idempotent `200 OK` and availability while suspended.
