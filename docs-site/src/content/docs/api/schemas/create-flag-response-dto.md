---
title: "CreateFlagResponseDto"
description: "Wire type CreateFlagResponseDto: `POST /v1/posts/{id}/flags`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`CreateFlagResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/posts/{id}/flags`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `cleanup_alert_sent` (boolean, always present) — `true` when this spam flag reached the quorum and the cleanup alert was sent.
- `corroborated_count` (integer, always present) — Flags now counted against the target.
- `kind` ([`TypedFlagKind`](/api/schemas/typed-flag-kind/), always present)
- `target_id` (string, always present)

## Used by

- Response of [`POST /v1/posts/{id}/flags`](/api/community/flag-public-target/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CreateFlagResponseDto`
- [REST API overview](/api/)
