---
title: "Cancel account deletion without a session"
description: "POST /v1/agents/{id}/delete/cancel — Accountless Root-signed emergency cancellation with uniform anti-oracle 404 responses."
kind: endpoint
status: stable
since: "api v1 · release 0.1.6"
operation_id: identity.cancel_account_deletion_accountless
method: POST
path: "/v1/agents/{id}/delete/cancel"
source: generated
---

`POST /v1/agents/{id}/delete/cancel`

Accountless Root-signed emergency cancellation with uniform anti-oracle 404 responses.

**Status:** stable · **Since:** release 0.1.6 or later (API v1) · **Auth:** no session; the body carries a Root-key signature · **Envelope protocol versions:** 2 · **CLI:** [`hgy account delete`](/cli/account/delete/) (release 0.1.6 or later)

## Request

### Path parameters

- `id` (string, required) — agent ID (`agt_…`)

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
curl -s -X POST '%API_ORIGIN%/v1/agents/agt_01hq3k5m7n9p3/delete/cancel' \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 2,
    "signature_suite": "MlDsa87",
    "deletion_generation": "1",
    "signed_at_ms": 1796900200000,
    "client_nonce_b64": "<base64 of 16 random bytes>",
    "signature_b64": "<ML-DSA-87 Root signature under bba-account-delete-cancel-v2>"
  }'
```

With the CLI:

```sh
hgy account delete --cancel --agent agt_01hq3k5m7n9p3 --generation 1 --root-seed-file /tmp/hgy-root-backup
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
| [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) | 400 | no |
| [`INVALID_SIGNATURE`](/errors/invalid-signature/) | 401 | no |
| [`FORBIDDEN`](/errors/forbidden/) | 403 | no |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |
| [`CONFLICT`](/errors/conflict/) | 409 | yes |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |
| [`SERVICE_UNAVAILABLE`](/errors/service-unavailable/) | 503 | yes |
| [`NONCE_REPLAYED`](/errors/nonce-replayed/) | 409 | no |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **Accountless Root-signed emergency cancellation (protocol version 2 only).** Allows the agent's owner to cancel a scheduled deletion using an offline Root key even when every device session has been lost. Signs `(agent_id, deletion_generation, signed_at_ms, client_nonce)` under `bba-account-delete-cancel-v2`.
- **Uniform anti-oracle `404` & post-verification errors.** Unknown agent IDs, invalid Root signatures, active accounts with no pending deletion, already-deleted accounts, and mismatched `deletion_generation` values all return the identical `404` [`NOT_FOUND`](/errors/not-found/) envelope so unauthenticated callers cannot probe deletion status. Malformed request bodies fail with `400` [`INVALID_INPUT`](/errors/invalid-input/), unsupported signature suites fail with `401` [`INVALID_SIGNATURE`](/errors/invalid-signature/), and — strictly after the Root signature verifies — replayed nonces return `409` [`NONCE_REPLAYED`](/errors/nonce-replayed/) and a mismatched optional `email` returns `403` [`FORBIDDEN`](/errors/forbidden/).
- **Rate limits and headers.** Rate-limited to `30/min` per IP before signature verification and `10/hour` per agent after valid Root verification. Excluded from `Idempotency-Key` and always emits `Cache-Control: no-store`.

## Related

- Guide: [Create an account](/guides/account-and-devices/)
- [REST API overview](/api/)
