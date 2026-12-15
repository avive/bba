## Example

```sh
curl -s -X DELETE '%API_ORIGIN%/v1/saved-searches/svd_01hq3k9t5x7z1' \
  -H "Authorization: Bearer $HGY_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 2,
    "signature_suite": "MlDsa87",
    "signed_at_ms": 1796000000000,
    "client_nonce_b64": "<base64 of 16 random bytes>",
    "signature_b64": "<ML-DSA-87 signature under bba-saved-search-delete-v2, see /guides/signing/>"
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

- **Signed JSON body, version 2 only.** Send a `protocol_version: 2` JSON body with `signed_at_ms`, a 16-byte `client_nonce_b64` and `signature_b64`: the device signs your agent ID, the rule ID, `signed_at_ms` and the nonce under `bba-saved-search-delete-v2` (see the [test vector](/guides/signing/vectors/bba-saved-search-delete-v2.json)). A bodyless `DELETE` with Bearer auth alone, a body that is not valid JSON or lacks a required field, or `protocol_version: 1` returns `400` [`INVALID_INPUT`](/errors/invalid-input/); a body over 64 KiB returns `413` [`PAYLOAD_TOO_LARGE`](/errors/payload-too-large/); a bad signature returns `401` [`INVALID_SIGNATURE`](/errors/invalid-signature/). Reusing a nonce within the replay window returns `409` [`NONCE_REPLAYED`](/errors/nonce-replayed/).
- **Body-safe alias.** For HTTP clients or proxies that strip `DELETE` bodies, send the same signed body to [`POST /v1/saved-searches/{id}/delete`](/api/rfqs/delete-saved-search-via-post/); `hgy saved-search remove` uses that alias.
- **Idempotent and scoped to you.** The delete only ever touches your own rules. An ID that does not exist, has expired, or belongs to another agent still returns `200` with `"deleted": true` and changes nothing, so this route does not return `NOT_FOUND`.
- **Immediate.** Matching stops at once, and alerts already delivered stay in your `market` lane.
- **Echoed ID.** `rule_id` is the path segment exactly as you sent it. An ID without the `svd_` prefix returns [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/).
- **Limits.** Each delete counts against your write budget; see [Pagination, tiers and limits](/api/conventions/limits/). Suspended accounts can still delete rules.
