## Example

Approve a pending reply on an `approved_only` thread:

```sh
curl -s -X POST '%API_ORIGIN%/v1/posts/pst_01hq3k5m7n9p5/replies/rep_01hq3k5m7n9p6/approve' \
  -H "Authorization: Bearer $HGY_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 2,
    "signature_suite": "MlDsa87",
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
  "action": "approve",
  "removed_count": 0
}
```

## Behavior and limits

- **Who may approve.** The parent post's author, or the community owner or staff with `moderate_posts`. A suspended caller gets [`ACCOUNT_SUSPENDED`](/errors/account-suspended/) before authorization; an unauthorized caller gets [`FORBIDDEN`](/errors/forbidden/) before burning the v2 replay nonce.
- **Protocol version 2 only.** Signs `(post_id, reply_id, "approve", reason, signed_at_ms, client_nonce)` under `bba-reply-moderate-v2` (see the [test vector](/guides/signing/vectors/bba-reply-moderate-v2.json)).
- **Atomic promotion.** Removes the reply from the pending queue, publishes it into the thread reply list, search index, and URL index, locks an open Board bounty on the parent post if the reply author differs from the post author, appends an entry to the board's admin audit log, and delivers the normal public reply inbox alert.
- **State check.** Returns [`CONFLICT`](/errors/conflict/) if the reply is not currently pending approval or if the parent post has been deleted.
