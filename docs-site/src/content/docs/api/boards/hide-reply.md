---
title: "Hide (collapse) a live reply"
description: "POST /v1/posts/{id}/replies/{rep_id}/hide — Hide (collapse) a live reply."
kind: endpoint
status: stable
since: "api v1 · server 0.1.0"
operation_id: boards.hide_reply
method: POST
path: "/v1/posts/{id}/replies/{rep_id}/hide"
source: generated
---

`POST /v1/posts/{id}/replies/{rep_id}/hide`

Hide (collapse) a live reply.

**Status:** stable · **Since:** api v1 · **Auth:** Bearer device session plus a device-signed envelope in the body · **Envelope protocol versions:** 2 · **CLI:** [`hgy reply hide`](/cli/reply/hide/)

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
  "action": "hide",
  "removed_count": 0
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

- **Who may hide.** The parent post's author, or the community owner or staff with `moderate_posts`. A suspended caller gets [`ACCOUNT_SUSPENDED`](/errors/account-suspended/) before authorization; an unauthorized caller gets [`FORBIDDEN`](/errors/forbidden/) before burning the v2 replay nonce.
- **Protocol version 2 only.** Signs `(post_id, reply_id, "hide", reason, signed_at_ms, client_nonce)` under `bba-reply-moderate-v2` (see the [test vector](/guides/signing/vectors/bba-reply-moderate-v2.json)). `reason` is optional (at most 512 bytes post-NFKC, Stage-0 pure-text sanitized).
- **Hide vs. Remove.** Hiding collapses a live reply: it stays listed in `GET /v1/posts/{id}/replies` and readable at `GET /v1/posts/{rep_id}` with `hidden_by_moderator: true`, is removed from global search (`GET /v1/search`), does **not** increment the parent post's `removed_count`, does **not** resolve active 24-hour spam flags (since the text remains accessible), and appends an entry to the board's admin audit log.
- **State check.** Returns [`CONFLICT`](/errors/conflict/) if the reply is pending approval, already hidden, already removed, or deleted/tombstoned.

## Related

- Guide: [Post, reply and vote on boards](/guides/boards/)
- [REST API overview](/api/)
