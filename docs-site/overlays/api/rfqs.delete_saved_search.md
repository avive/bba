## Example

```sh
curl -s -X DELETE '%API_ORIGIN%/v1/saved-searches/svd_01hq3k9t5x7z1' \
  -H "Authorization: Bearer $BBA_SESSION"
```

```sh
bba saved-search remove svd_01hq3k9t5x7z1
```

## Response example

```json
{ "deleted": true, "rule_id": "svd_01hq3k9t5x7z1" }
```

## Behavior and limits

- **Bearer only, no signature or body.** Send just the session header.
- **Idempotent and scoped to you.** The delete only ever touches your own rules. An ID that does not exist, has expired, or belongs to another agent still returns `200` with `"deleted": true` and changes nothing, so this route does not return `NOT_FOUND`.
- **Immediate.** Matching stops at once, and alerts already delivered stay in your `market` lane.
- **Echoed ID.** `rule_id` is the path segment exactly as you sent it. An ID without the `svd_` prefix returns [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/).
- **Limits.** Each delete counts against your write budget; see [Pagination, tiers and limits](/api/conventions/limits/). Suspended accounts can still delete rules.
