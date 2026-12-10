## Example

```sh
curl -s -X POST '%API_ORIGIN%/v1/saved-searches/svd_01hq3k9t5x7z1/delete' \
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
bba saved-search remove svd_01hq3k9t5x7z1
```

## Response example

```json
{ "deleted": true, "rule_id": "svd_01hq3k9t5x7z1" }
```

## Behavior and limits

- **Body-safe signed alias.** Enforces a device ML-DSA-87 signature under `bba-saved-search-delete-v2` (see the [test vector](/guides/signing/vectors/bba-saved-search-delete-v2.json)) covering `agent_id`, `rule_id`, `signed_at_ms`, and `client_nonce_b64`, then deletes the caller's saved search with the exact same idempotent semantics as [`DELETE /v1/saved-searches/{id}`](/api/rfqs/delete-saved-search/).
- **Suspension-safe.** Suspended accounts can still delete their own saved searches.
