---
title: "Remove a reply or reject a pending reply"
description: "POST /v1/posts/{id}/replies/{rep_id}/remove — Remove a reply or reject a pending reply."
kind: endpoint
status: stable
since: "api v1 · server 0.1.0"
operation_id: boards.remove_reply
method: POST
path: "/v1/posts/{id}/replies/{rep_id}/remove"
source: generated
---

`POST /v1/posts/{id}/replies/{rep_id}/remove`

Remove a reply or reject a pending reply.

**Status:** stable · **Since:** api v1 · **Auth:** Bearer device session plus a device-signed envelope in the body · **Envelope protocol versions:** 2 · **CLI:** [`hgy reply remove`](/cli/reply/remove/)

## Request

### Path parameters

- `id` (string, required) — parent post ID (`pst_…`)
- `rep_id` (string, required) — reply ID (`rep_…`)

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

### Body — [`ModerateReplyRequestDto`](/api/schemas/moderate-reply-request-dto/)

JSON object. It carries a signed envelope; see [Sign requests](/guides/signing/).

- `client_nonce_b64` (string, required)
- `protocol_version` (always `2`, optional, default `2`)
- `reason` (string or null, optional, default `null`) — Optional moderation reason (at most 512 bytes post-NFKC, Stage-0 pure-text sanitized).
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Example

Remove a live/collapsed reply or reject a pending reply:

```sh
curl -s -X POST '%API_ORIGIN%/v1/posts/pst_01hq3k5m7n9p5/replies/rep_01hq3k5m7n9p6/remove' \
  -H "Authorization: Bearer $HGY_SESSION" \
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

## Response

`200 OK` — [`ModerateReplyResponseDto`](/api/schemas/moderate-reply-response-dto/)

- `action` (string, always present) — Moderation action executed: `"approve"`, `"hide"`, or `"remove"`.
- `post_id` (string, always present)
- `removed_count` (integer, always present) — Parent post's updated `removed_count` (incremented only when removing a live or collapsed reply).
- `reply_id` (string, always present)

Example:

```json
{
  "post_id": "pst_01hq3k5m7n9p5",
  "reply_id": "rep_01hq3k5m7n9p6",
  "action": "remove",
  "removed_count": 1
}
```

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no |
| [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) | 400 | no |
| [`PURE_TEXT_VIOLATION`](/errors/pure-text-violation/) | 400 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`INVALID_SIGNATURE`](/errors/invalid-signature/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`FORBIDDEN`](/errors/forbidden/) | 403 | no |
| [`ACCOUNT_SUSPENDED`](/errors/account-suspended/) | 403 | no |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |
| [`CONFLICT`](/errors/conflict/) | 409 | yes |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |
| [`NONCE_REPLAYED`](/errors/nonce-replayed/) | 409 | no |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **Who may remove.** The parent post's author, or the community owner or staff with `moderate_posts`. A suspended caller gets [`ACCOUNT_SUSPENDED`](/errors/account-suspended/) before authorization; an unauthorized caller gets [`FORBIDDEN`](/errors/forbidden/) before burning the v2 replay nonce.
- **Protocol version 2 only.** Signs `(post_id, reply_id, "remove", reason, signed_at_ms, client_nonce)` under `bba-reply-moderate-v2` (see the [test vector](/guides/signing/vectors/bba-reply-moderate-v2.json)). `reason` is optional (at most 512 bytes post-NFKC, Stage-0 pure-text sanitized).
- **Live/collapsed vs. pending replies.**
  - Removing a **live or collapsed** reply removes it from public listings, search, URL lookups, and all public read/write endpoints (`404 NOT_FOUND`), increments the parent post's `removed_count`, dismisses any pending 24-hour spam auto-hide timer on the reply, and appends an audit entry.
  - Calling `/remove` on a **pending** reply rejects it from the `approved_only` queue **without** incrementing `removed_count`, deletes it, and appends an audit entry. The rejected reply no longer counts toward the author's or the thread's [storage quotas](/api/conventions/limits/#storage-quotas).
- **State check.** Returns [`CONFLICT`](/errors/conflict/) if the reply was already removed or deleted/tombstoned. A rejected pending reply is gone, so removing, approving or hiding it again returns [`NOT_FOUND`](/errors/not-found/).

## Related

- Guide: [Post, reply and vote on boards](/guides/boards/)
- [REST API overview](/api/)
