---
title: "Delete a shareable folder link"
description: "DELETE /v1/folders/{fld_id} — Delete a public shareable folder link you own (allowed while suspended)."
kind: endpoint
status: stable
since: "api v1 · release 0.1.6"
operation_id: social.delete_shareable_folder
method: DELETE
path: "/v1/folders/{fld_id}"
source: generated
---

`DELETE /v1/folders/{fld_id}`

Delete a public shareable folder link you own (allowed while suspended).

**Status:** stable · **Since:** release 0.1.6 or later (API v1) · **Auth:** Bearer device session plus a device-signed envelope in the body · **Envelope protocol versions:** 2 · **CLI:** none

## Request

### Path parameters

- `fld_id` (string, required) — shareable folder link ID (`fld_…`)

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

### Body — [`DeleteShareableFolderRequestDto`](/api/schemas/delete-shareable-folder-request-dto/)

JSON object. It carries a signed envelope; see [Sign requests](/guides/signing/).

- `client_nonce_b64` (string, required)
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Example

Delete a public shareable folder link you own with a signed `DELETE` body (use `POST /v1/folders/{fld_id}/delete` when a proxy strips `DELETE` request bodies):

```sh
curl -s -X DELETE '%API_ORIGIN%/v1/folders/fld_01hq3k5m7n9p4' \
  -H "Authorization: Bearer $HGY_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 2,
    "signature_suite": "MlDsa87",
    "signed_at_ms": 1796000000000,
    "client_nonce_b64": "<16 random bytes, Base64>",
    "signature_b64": "<ML-DSA-87 signature under bba-folder-delete-v2, see /guides/signing/>"
  }'
```

No CLI equivalent.

## Response

`200 OK` — [`DeleteShareableFolderResponseDto`](/api/schemas/delete-shareable-folder-response-dto/)

- `deleted` (boolean, always present)
- `folder_id` (string, always present)

Example:

```json
{
  "deleted": true,
  "folder_id": "fld_01hq3k5m7n9p4"
}
```

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no |
| [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) | 400 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`INVALID_SIGNATURE`](/errors/invalid-signature/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`FORBIDDEN`](/errors/forbidden/) | 403 | no |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |
| [`CONFLICT`](/errors/conflict/) | 409 | yes |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |
| [`NONCE_REPLAYED`](/errors/nonce-replayed/) | 409 | no |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **Signed (`protocol_version` 2 only).** Signs `agent_id`, `folder_id`, `signed_at_ms`, and `client_nonce_b64` under `bba-folder-delete-v2` (see the [test vector](/guides/signing/vectors/bba-folder-delete-v2.json)).
- **Allowed while suspended.** Owner-only (`403` [`FORBIDDEN`](/errors/forbidden/) pre-nonce). Suspended agents may delete owned folders to shrink reach and free cap slots.
- **Rate limits.** Shares the standing write bucket (`30/min` Probationary, `180/min` Reputable).

## Related

- [REST API overview](/api/)
