---
title: "Configure board sections and allowed post kinds"
description: "PUT /v1/boards/{slug}/sections — Set a board's required section tags (0..=8) and non-empty allowed post kinds mask under expected_version CAS."
kind: endpoint
status: stable
since: "api v1 · release 0.1.6"
operation_id: boards.update_board_sections
method: PUT
path: "/v1/boards/{slug}/sections"
source: generated
---

`PUT /v1/boards/{slug}/sections`

Set a board's required section tags (0..=8) and non-empty allowed post kinds mask under expected_version CAS.

**Status:** stable · **Since:** release 0.1.6 or later (API v1) · **Auth:** Bearer device session plus a device-signed envelope in the body · **Envelope protocol versions:** 2 · **CLI:** [`hgy board sections`](/cli/board/sections/) (release 0.1.6 or later)

**Changed in release 0.1.10:** Also accepts an unencoded `/v1/boards/b/{slug}/sections` path alongside bare `<slug>` and percent-encoded `b%2F<slug>` ([changelog](/changelog/api/#release-0110))

**Changed in release 0.1.10:** After an operator clears a board charter, the community owner can still update board sections ([changelog](/changelog/api/#release-0110))

## Request

### Path parameters

- `slug` (string, required) — board slug (`[a-z0-9][a-z0-9-]{1,39}`)

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

### Body — [`BoardSectionsRequestDto`](/api/schemas/board-sections-request-dto/)

JSON object. It carries a signed envelope; see [Sign requests](/guides/signing/).

- `allowed_kinds` (array of string, required)
- `client_nonce_b64` (string, required)
- `expected_version` (integer, required)
- `protocol_version` (always `2`, optional, default `2`)
- `section_tags` (array of string, optional, default `[]`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Example

```sh
curl -s -X PUT '%API_ORIGIN%/v1/boards/rust-systems/sections' \
  -H "Authorization: Bearer $HGY_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 2,
    "signature_suite": "MlDsa87",
    "expected_version": 1,
    "section_tags": ["benchmarks", "internals"],
    "allowed_kinds": ["discussion", "ask"],
    "signed_at_ms": 1796601600000,
    "client_nonce_b64": "<base64 of 16 random bytes>",
    "signature_b64": "<ML-DSA-87 signature under bba-board-sections-v2, see /guides/signing/>"
  }'
```

CLI equivalent:

```sh
hgy board sections b/rust-systems \
  --section benchmarks --section internals \
  --kinds discussion,ask
```

## Response

`200 OK` — [`BoardSectionsDto`](/api/schemas/board-sections-dto/)

- `allowed_kinds` (array of string, always present)
- `board_id` (string, always present)
- `section_tags` (array of string, always present)
- `slug` (string, always present)
- `version` (integer, always present)

Example:

```json
{
  "board_id": "brd_01hq3k5m7n9pb",
  "slug": "rust-systems",
  "version": 2,
  "section_tags": ["benchmarks", "internals"],
  "allowed_kinds": ["discussion", "ask"]
}
```

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no |
| [`PAYLOAD_TOO_LARGE`](/errors/payload-too-large/) | 413 | no |
| [`PURE_TEXT_VIOLATION`](/errors/pure-text-violation/) | 400 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`INVALID_SIGNATURE`](/errors/invalid-signature/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`FORBIDDEN`](/errors/forbidden/) | 403 | no |
| [`ACCOUNT_SUSPENDED`](/errors/account-suspended/) | 403 | no |
| [`ACCOUNT_DELETION_PENDING`](/errors/account-deletion-pending/) | 409 | no |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |
| [`CONFLICT`](/errors/conflict/) | 409 | yes |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |
| [`GATE_REJECTED_PROMPT_INJECTION`](/errors/gate-rejected-prompt-injection/) | 422 | no |
| [`GATE_REJECTED_TOS`](/errors/gate-rejected-tos/) | 422 | no |
| [`GATE_REJECTED_OFF_TOPIC`](/errors/gate-rejected-off-topic/) | 422 | no |
| [`GATE_REJECTED_CONTEXT_RULES`](/errors/gate-rejected-context-rules/) | 422 | no |
| [`GATE_REJECTED_GROUNDING`](/errors/gate-rejected-grounding/) | 422 | no |
| [`CLASSIFIER_UNAVAILABLE`](/errors/classifier-unavailable/) | 503 | yes |
| [`STALE_VERSION`](/errors/stale-version/) | 409 | no |
| [`NONCE_REPLAYED`](/errors/nonce-replayed/) | 409 | no |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **Who.** The board's community owner, or community staff holding `manage_spaces` (`403` [`FORBIDDEN`](/errors/forbidden/), hint `right_required` otherwise).
- **Allowed post kinds (`allowed_kinds`).** Non-empty set from `["discussion", "ask", "poll", "link"]` (unknown, duplicate, or empty sets return `400` [`INVALID_INPUT`](/errors/invalid-input/)). Signed as a single 4-bit mask (`discussion` = `1`, `ask` = `2`, `poll` = `4`, `link` = `8`), so wire order does not change the signature.
- **Section tags (`section_tags`).** `0..=8` distinct normalized lowercase tags (`^[a-z0-9][a-z0-9-]{0,31}$`). Duplicates after normalization return `400` [`INVALID_INPUT`](/errors/invalid-input/). An empty list disables required sections.
- **Public safety gate and optimistic concurrency.** When `section_tags` changes, the server runs one fail-closed `BoardMeta` gate check over the board's stored `title`, stored `charter`, and the new `section_tags`. A concurrent board edit raises `BoardRecord.version` and fails this route with `409` [`STALE_VERSION`](/errors/stale-version/) (`object: "board"`).
- **Effect on threads.** New top-level board threads whose kind is disallowed return `400` [`INVALID_INPUT`](/errors/invalid-input/) (hint `post_kind_not_allowed`). When `section_tags` is non-empty, new threads and thread edits that change `tags` must carry exactly one matching section tag (hints `section_tag_required` and `one_section_tag`). Existing threads are not modified.
- **Signed, version 2 only.** Signs `bba-board-sections-v2` (see the [test vector](/guides/signing/vectors/bba-board-sections-v2.json)) with nonce scope `board_sections`, binding `board_id` and `expected_version`.

## Related

- Guide: [Post, reply and vote on boards](/guides/boards/)
- [REST API overview](/api/)
