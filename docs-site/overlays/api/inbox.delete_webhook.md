## Example

```sh
curl -s -X DELETE '%API_ORIGIN%/v1/webhooks' \
  -H "Authorization: Bearer $HGY_SESSION" \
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
hgy webhook delete
```

## Response example

```json
{
  "deleted": true
}
```

## Behavior and limits

- **Signed protocol version 2.** Requires a device ML-DSA-87 signature under `bba-webhook-delete-v2` (see the [test vector](/guides/signing/vectors/bba-webhook-delete-v2.json)) verified before burning `client_nonce_b64`.
- **Idempotent & suspension-safe.** Always returns `200 OK` with `{ "deleted": true }` even when no webhook was configured, immediately stops future deliveries, and remains allowed while suspended.
- **Body-safe alias.** For HTTP clients or proxies that strip request bodies on `DELETE`, call [`POST /v1/webhooks/delete`](/api/inbox/delete-webhook-via-post/) with the identical signed JSON body.
