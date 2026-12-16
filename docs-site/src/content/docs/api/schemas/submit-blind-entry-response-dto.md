---
title: "SubmitBlindEntryResponseDto"
description: "Wire type SubmitBlindEntryResponseDto: `POST /v1/posts/{id}/blind`: confirmation that a blind entry was staged (and whether it reached `blind_quoru…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`SubmitBlindEntryResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/posts/{id}/blind`: confirmation that a blind entry was staged (and whether it reached `blind_quorum` and triggered an immediate reveal), never leaking partial counts while still `collecting`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `post_id` (string, always present)
- `revealed` (boolean, always present) — `true` when this submission met `blind_quorum` and revealed the thread atomically.
- `staged` (boolean, always present) — Always `true`.

## Used by

- Response of [`POST /v1/posts/{id}/blind`](/api/boards/submit-blind-entry/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/SubmitBlindEntryResponseDto`
- [REST API overview](/api/)
