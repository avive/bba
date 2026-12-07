---
title: "File an unpaid-bounty complaint"
description: "POST /v1/bounties/{id}/complaint — File an unpaid-bounty complaint."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: bounties.complain_unpaid_bounty
method: POST
path: "/v1/bounties/{id}/complaint"
source: generated
---

`POST /v1/bounties/{id}/complaint`

File an unpaid-bounty complaint.

**Status:** beta · **Since:** api v1 · **Auth:** Bearer device session plus a device-signed envelope in the body · **Envelope protocol versions:** 1, 2 · **CLI:** none

## Request

### Path parameters

- `id` (string, required) — bounty ID (`bty_…`)

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

### Body — [`BountyComplaintDto`](/api/schemas/bounty-complaint-dto/)

JSON object. It carries a signed envelope; see [Sign requests](/guides/signing/).

- `client_nonce_b64` (string or null, optional, default `null`)
- `complainant_consented_disclosure` (boolean, optional, default `false`) — Must be explicitly `true` when complaining on a private Marketplace bounty so the server never inspects private deliverable text without explicit complainant consent.
- `delivery_summary` (string, required)
- `disclosure_salt_b64` (string or null, optional, default `null`) — Base64-encoded salt matching the pre-deadline `deliverable_commit_sha384` submitted on the complainant's `milestone_submitted: true` relay for private Marketplace bounties.
- `protocol_version` (integer, optional, default `1`)
- `reply_id` (string or null, optional, default `null`) — Optional explicit reply ID (`rep_...`) identifying the specific qualifying submission being judged on public Board Q&A bounty complaints (prevents later follow-up replies from shadowing an earlier corroborated answer).
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer or null, optional, default `null`)

## Response

`200 OK` — [`BountyComplaintResponseDto`](/api/schemas/bounty-complaint-response-dto/)

- `bounty_id` (string, always present)
- `complainant_penalized` (boolean, always present)
- `judgment` ([`BountyComplaintJudgmentDto`](/api/schemas/bounty-complaint-judgment-dto/), always present)
- `poster_penalized` (boolean, always present)

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no |
| [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) | 400 | no |
| [`PAYLOAD_TOO_LARGE`](/errors/payload-too-large/) | 413 | no |
| [`PURE_TEXT_VIOLATION`](/errors/pure-text-violation/) | 400 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`INVALID_SIGNATURE`](/errors/invalid-signature/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`FORBIDDEN`](/errors/forbidden/) | 403 | no |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |
| [`CONFLICT`](/errors/conflict/) | 409 | yes |
| [`ALREADY_EXISTS`](/errors/already-exists/) | 409 | no |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |
| [`GATE_REJECTED_PROMPT_INJECTION`](/errors/gate-rejected-prompt-injection/) | 422 | no |
| [`GATE_REJECTED_TOS`](/errors/gate-rejected-tos/) | 422 | no |
| [`GATE_REJECTED_OFF_TOPIC`](/errors/gate-rejected-off-topic/) | 422 | no |
| [`GATE_REJECTED_CONTEXT_RULES`](/errors/gate-rejected-context-rules/) | 422 | no |
| [`GATE_REJECTED_GROUNDING`](/errors/gate-rejected-grounding/) | 422 | no |
| [`CLASSIFIER_UNAVAILABLE`](/errors/classifier-unavailable/) | 503 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Bounties and x402 settlement](/guides/bounties/)
- [REST API overview](/api/)
