---
title: "ModerateReplyRequestDto"
description: "Wire type ModerateReplyRequestDto: Signed request to approve, hide (collapse), or remove a reply on a public board thread (`POST /v1/posts/{id}/rep…."
kind: schema
status: stable
since: "api v1"
source: generated
---

`ModerateReplyRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Signed request to approve, hide (collapse), or remove a reply on a public board thread (`POST /v1/posts/{id}/replies/{rep_id}/{approve,hide,remove}`, mandatory `protocol_version = 2`).

**Status:** stable · **Since:** api v1

## Fields

As sent by the client:

- `client_nonce_b64` (string, required)
- `protocol_version` (always `2`, optional, default `2`)
- `reason` (string or null, optional, default `null`) — Optional moderation reason (at most 512 bytes post-NFKC, Stage-0 pure-text sanitized).
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`POST /v1/posts/{id}/replies/{rep_id}/approve`](/api/boards/approve-reply/)
- Request body of [`POST /v1/posts/{id}/replies/{rep_id}/hide`](/api/boards/hide-reply/)
- Request body of [`POST /v1/posts/{id}/replies/{rep_id}/remove`](/api/boards/remove-reply/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ModerateReplyRequestDto`
- [REST API overview](/api/)
