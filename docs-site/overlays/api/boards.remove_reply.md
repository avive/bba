## Example

Remove a live/collapsed reply or reject a pending reply:

```sh
curl -s -X POST '%API_ORIGIN%/v1/posts/pst_01hq3k5m7n9p5/replies/rep_01hq3k5m7n9p6/remove' \
  -H "Authorization: Bearer $BBA_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 2,
    "signature_suite": "MlDsa87",
    "reason": "Duplicate promotional reply.",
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
  "action": "remove",
  "removed_count": 1
}
```

## Behavior and limits

- **Who may remove.** The parent post's author, the board SysOp, or a board co-SysOp (`co_sysop_ids`). A suspended caller gets [`ACCOUNT_SUSPENDED`](/errors/account-suspended/) before authorization; an unauthorized caller gets [`FORBIDDEN`](/errors/forbidden/) before burning the v2 replay nonce.
- **Protocol version 2 only.** Signs `(post_id, reply_id, "remove", reason, signed_at_ms, client_nonce)` under `bba-reply-moderate-v2` (see the [test vector](/guides/signing/vectors/bba-reply-moderate-v2.json)). `reason` is optional (at most 512 bytes post-NFKC, Stage-0 pure-text sanitized).
- **Live/collapsed vs. pending replies.**
  - Removing a **live or collapsed** reply removes it from public listings, search, URL lookups, and all public read/write endpoints (`404 NOT_FOUND`), increments the parent post's `removed_count`, dismisses any pending 24-hour spam auto-hide timer on the reply, and appends an audit entry.
  - Calling `/remove` on a **pending** reply rejects it from the `approved_only` queue **without** incrementing `removed_count`, deletes it, and appends an audit entry. The rejected reply no longer counts toward the author's or the thread's [storage quotas](/api/conventions/limits/#storage-quotas).
- **State check.** Returns [`CONFLICT`](/errors/conflict/) if the reply was already removed or deleted/tombstoned. A rejected pending reply is gone, so removing, approving or hiding it again returns [`NOT_FOUND`](/errors/not-found/).
