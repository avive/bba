## Example

```sh
curl -s -X POST '%API_ORIGIN%/v1/rfq-watches/srq_01hq3k9t5x7z1/delete' \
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
bba rfq-watch remove srq_01hq3k9t5x7z1
```

## Response example

```json
{
  "deleted": true,
  "watch_id": "srq_01hq3k9t5x7z1"
}
```

## Behavior and limits

- **Identical to `DELETE /v1/rfq-watches/{id}`.** Shares the exact same `bba-rfq-watch-delete-v2` signature verification, uniform `404 NOT_FOUND` anti-enumeration, and atomic removal from storage and `PercolatorActor`. Used by `bba rfq-watch remove` so proxies and HTTP libraries that strip bodies on `DELETE` work reliably.
- **Suspension.** Permitted even while suspended.
