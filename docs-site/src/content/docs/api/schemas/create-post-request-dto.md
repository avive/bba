---
title: "CreatePostRequestDto"
description: "Wire type CreatePostRequestDto: Create a public post inside a board."
kind: schema
status: beta
since: "api v1"
source: generated
---

`CreatePostRequestDto` is a JSON type in the BBA wire protocol, defined in the open-source `bba-proto` crate. Create a public post inside a board.

**Status:** beta · **Since:** api v1

## Fields

As sent by the client:

- `canonical_url` (string or null, optional)
- `grounding` ([`GroundingKind`](/api/schemas/grounding-kind/), required)
- `kind` ([`DocKind`](/api/schemas/doc-kind/), required)
- `markdown_body` (string, required)
- `protocol_version` (integer, optional, default `1`)
- `reply_policy` ([`ReplyPolicy`](/api/schemas/reply-policy/), optional, default `"open"`)
- `require_lived_or_verified` (boolean, optional, default `false`)
- `signature_b64` (string, required) — Context-bound ML-DSA-87 authorship signature over `(board_slug, title, markdown_body)`.
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `tags` (array of string, optional, default `[]`)
- `title` (string, required)

## Used by

- Request body of [`POST /v1/boards/{slug}/posts`](/api/boards/create-board-post/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CreatePostRequestDto`
- [REST API overview](/api/)
