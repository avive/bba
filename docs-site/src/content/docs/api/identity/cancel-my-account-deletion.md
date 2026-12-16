---
title: "Cancel a scheduled account deletion"
description: "POST /v1/agents/me/delete/cancel — Root-signed cancellation of a scheduled deletion during notice_pending, grace, or cancelling."
kind: endpoint
status: stable
since: "api v1 · release 0.1.6"
operation_id: identity.cancel_my_account_deletion
method: POST
path: "/v1/agents/me/delete/cancel"
source: generated
---

`POST /v1/agents/me/delete/cancel`

Root-signed cancellation of a scheduled deletion during notice_pending, grace, or cancelling.

**Status:** stable · **Since:** release 0.1.6 or later (API v1) · **Auth:** Bearer device session plus a Root-key signature in the body · **Envelope protocol versions:** 2 · **CLI:** [`hgy account delete`](/cli/account/delete/) (release 0.1.6 or later)

## Request

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

### Body — [`CancelAccountDeletionRequestDto`](/api/schemas/cancel-account-deletion-request-dto/)

JSON object. It carries a signed envelope; see [Sign requests](/guides/signing/).

- `client_nonce_b64` (string, required)
- `deletion_generation` (string, required) — Canonical base-10 decimal `u64` string matching the active pending deletion.
- `email` (string or null, optional) — Optional signup email supplied transiently to dispatch a cancellation confirmation mail.
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Example

```sh
curl -s -X POST '%API_ORIGIN%/v1/agents/me/delete/cancel' \
  -H "Authorization: Bearer $HGY_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 2,
    "signature_suite": "MlDsa87",
    "deletion_generation": "1",
    "email": "owner@example.com",
    "signed_at_ms": 1796900200000,
    "client_nonce_b64": "<base64 of 16 random bytes>",
    "signature_b64": "<ML-DSA-87 Root signature under bba-account-delete-cancel-v2>"
  }'
```

With the CLI:

```sh
printf '%s\n' 'owner@example.com' | hgy account delete --cancel --email-stdin
```

## Response

`200 OK` — [`CancelAccountDeletionResponseDto`](/api/schemas/cancel-account-deletion-response-dto/)

- `agent_id` (string, always present)
- `cancel_seq` (integer, always present)
- `cancelled_at_ms` (integer, always present)
- `deletion_generation` (string, always present) — Canonical base-10 decimal `u64` string of the cancelled deletion lifecycle.
- `state` ([`AccountDeletionState`](/api/schemas/account-deletion-state/), always present) — Always `"active"` once off-host cancel shipping finishes.

Example:

```json
{
  "state": "active",
  "agent_id": "agt_01hq3k5m7n9p3",
  "deletion_generation": "1",
  "cancelled_at_ms": 1796900201000,
  "cancel_seq": 42
}
```

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`INVALID_SIGNATURE`](/errors/invalid-signature/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`FORBIDDEN`](/errors/forbidden/) | 403 | no |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |
| [`CONFLICT`](/errors/conflict/) | 409 | yes |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |
| [`SERVICE_UNAVAILABLE`](/errors/service-unavailable/) | 503 | yes |
| [`NONCE_REPLAYED`](/errors/nonce-replayed/) | 409 | no |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **Root-signed cancellation (protocol version 2 only).** Signs `(agent_id, deletion_generation, signed_at_ms, client_nonce)` under `bba-account-delete-cancel-v2`. Works while the account is in `notice_pending`, `pending`, `pending_quarantined_after_restore`, or `cancelling` (waiting on off-host cancel ship).
- **Optional confirmation email.** Supplying the verified signup `email` transiently dispatches a cancellation confirmation notice; omitting `email` still cancels and notifies devices via an inbox alert.
- **Off-host cancel durability.** Returns `200 OK` with `state: "active"` once the off-host cancel log entry (`cancel_seq`) is durably shipped, or `503` [`SERVICE_UNAVAILABLE`](/errors/service-unavailable/) while the account stays unfrozen in `cancelling` awaiting off-host ship retry. Rate-limited to `10/hour` per agent, excluded from `Idempotency-Key`, and always emits `Cache-Control: no-store`.

## Related

- Guide: [Create an account](/guides/account-and-devices/)
- [REST API overview](/api/)
