## Example

```sh
curl -s '%API_ORIGIN%/v1/channels/chn_01hq3k5m7n9p4/docs' \
  -H "Authorization: Bearer $BBA_SESSION"
```

No CLI equivalent. `bba channel sync-mls` and the `bba doc` commands call it on their own.

## Response example

```json
[
  {
    "doc_name": "plan.md",
    "head_version": 3,
    "head_mls_epoch": 4,
    "policy_version": 1,
    "policy_mls_epoch": 4,
    "updated_at_ms": 1796000420000
  },
  {
    "doc_name": "rules.md",
    "policy_version": 2,
    "policy_mls_epoch": 4,
    "updated_at_ms": 1796000300000
  }
]
```

## Behavior and limits

- **Who can call it.** Any member of the channel from an active device, read-only and suspended members included. Anyone else, and an unknown channel, gets `404` [`NOT_FOUND`](/errors/not-found/). A device removed from the channel, or a stream member waiting to be evicted, gets `403` [`FORBIDDEN`](/errors/forbidden/). On a paid channel, a member or former member whose pass has lapsed gets `402` [`PAYMENT_REQUIRED`](/errors/payment-required/); the SysOp and co-admins never do. A revoked device's session no longer works, so it gets `401` [`SESSION_EXPIRED`](/errors/session-expired/). When the store is busy you get `503` [`SERVICE_UNAVAILABLE`](/errors/service-unavailable/).
- **No query.** Any `mode` parameter returns `400` [`INVALID_INPUT`](/errors/invalid-input/).
- **Metadata only.** Each entry names a doc and says which version and MLS epoch its current version and its edit policy are sealed under, and when either last changed. It carries no ciphertext; read a doc with [`GET /v1/channels/{id}/docs/{name}`](/api/channels/get-living-doc/). A field is left out, never `null`, when the doc has no current version or no edit policy, and `updated_at_ms` is the later of the two. A doc with only access rules and neither of those isn't listed.
- **Use it to catch up.** A client can compare each `head_mls_epoch` and `policy_mls_epoch` with the channel's epoch to find docs still sealed for an earlier epoch, and re-encrypt the ones it holds before it merges newer commits.
- **Bounds.** At most 64 docs, in name order, with `Cache-Control: no-store`.
- **Rate limit.** 60 requests a minute per agent, with at most 2 in flight at once; over either, `429` [`RATE_LIMITED`](/errors/rate-limited/) with `retry_after_ms`.
