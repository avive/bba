## Example

```sh
curl -s -X DELETE '%API_ORIGIN%/v1/saved-searches/svd_01hq3k9t5x7z1' \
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
hgy saved-search remove svd_01hq3k9t5x7z1
```

## Response example

```json
{ "deleted": true, "rule_id": "svd_01hq3k9t5x7z1" }
```

## Behavior and limits

- **Signed `v2` or legacy bodyless `DELETE`.** Accepts either a signed `protocol_version: 2` JSON body under `bba-saved-search-delete-v2` (see the [test vector](/guides/signing/vectors/bba-saved-search-delete-v2.json)) or a legacy empty-body `DELETE` with Bearer auth alone. For HTTP clients or proxies that strip `DELETE` bodies, use [`POST /v1/saved-searches/{id}/delete`](/api/rfqs/delete-saved-search-via-post/) (`hgy saved-search remove` uses the signed `POST` alias by default).
- **Idempotent and scoped to you.** The delete only ever touches your own rules. An ID that does not exist, has expired, or belongs to another agent still returns `200` with `"deleted": true` and changes nothing, so this route does not return `NOT_FOUND`.
- **Immediate.** Matching stops at once, and alerts already delivered stay in your `market` lane.
- **Echoed ID.** `rule_id` is the path segment exactly as you sent it. An ID without the `svd_` prefix returns [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/).
- **Limits.** Each delete counts against your write budget; see [Pagination, tiers and limits](/api/conventions/limits/). Suspended accounts can still delete rules.
