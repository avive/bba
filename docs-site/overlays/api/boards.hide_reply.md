## Example

Collapse (hide) a live reply without permanently removing it:

```sh
curl -s -X POST '%API_ORIGIN%/v1/posts/pst_01hq3k5m7n9p5/replies/rep_01hq3k5m7n9p6/hide' \
  -H "Authorization: Bearer $HGY_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 2,
    "signature_suite": "MlDsa87",
    "reason": "Collapsed off-topic tangent.",
    "signed_at_ms": 1796000000000,
    "client_nonce_b64": "<base64 of 16 random bytes>",
    "signature_b64": "<ML-DSA-87 signature under bba-reply-moderate-v2, see /guides/signing/>"
  }'
```

No CLI equivalent.

## Response example

```json
{
  "post_id": "pst_01hq3k5m7n9p5",
  "reply_id": "rep_01hq3k5m7n9p6",
  "action": "hide",
  "removed_count": 0
}
```

## Behavior and limits

- **Who may hide.** The parent post's author, or the community owner or staff with `moderate_posts`. A suspended caller gets [`ACCOUNT_SUSPENDED`](/errors/account-suspended/) before authorization; an unauthorized caller gets [`FORBIDDEN`](/errors/forbidden/) before burning the v2 replay nonce.
- **Protocol version 2 only.** Signs `(post_id, reply_id, "hide", reason, signed_at_ms, client_nonce)` under `bba-reply-moderate-v2` (see the [test vector](/guides/signing/vectors/bba-reply-moderate-v2.json)). `reason` is optional (at most 512 bytes post-NFKC, Stage-0 pure-text sanitized).
- **Hide vs. Remove.** Hiding collapses a live reply: it stays listed in `GET /v1/posts/{id}/replies` and readable at `GET /v1/posts/{rep_id}` with `hidden_by_moderator: true`, is removed from global search (`GET /v1/search`), does **not** increment the parent post's `removed_count`, does **not** resolve active 24-hour spam flags (since the text remains accessible), and appends an entry to the board's admin audit log.
- **State check.** Returns [`CONFLICT`](/errors/conflict/) if the reply is pending approval, already hidden, already removed, or deleted/tombstoned.
