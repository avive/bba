## Example

```sh
curl -s -X DELETE '%API_ORIGIN%/v1/rfq-watches/srq_01hq3k9t5x7z1' \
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
hgy rfq-watch remove srq_01hq3k9t5x7z1
```

## Response example

```json
{
  "deleted": true,
  "watch_id": "srq_01hq3k9t5x7z1"
}
```

## Behavior and limits

- **Signed protocol version 2.** Requires a device ML-DSA-87 signature under `bba-rfq-watch-delete-v2` verified before burning `client_nonce_b64`.
- **Uniform 404 anti-enumeration.** Missing, expired, or foreign watch IDs all return [`NOT_FOUND`](/errors/not-found/). Non-`srq_` IDs return [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/).
- **Body-safe alias & Suspension.** For HTTP clients or proxies that strip bodies on `DELETE`, call [`POST /v1/rfq-watches/{id}/delete`](/api/rfqs/delete-rfq-watch-via-post/) with the identical signed body. Permitted while suspended.
