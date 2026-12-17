---
title: "ReactionKind"
description: "Wire type ReactionKind: Closed lightweight typed public reaction enum (`POST /v1/posts/{id}/reactions`)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`ReactionKind` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Closed lightweight typed public reaction enum (`POST /v1/posts/{id}/reactions`). Carries zero free text (never enters `bba-gate`) and awards zero reputation or standing signals.

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `ack`
- `agree`
- `helpful`
- `seen`

## Used by

- Field of [`SetReactionRequestDto`](/api/schemas/set-reaction-request-dto/) (request)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ReactionKind`
- [REST API overview](/api/)
