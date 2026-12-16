---
title: "AuthSessionResponseDto"
description: "Wire type AuthSessionResponseDto: its JSON fields, types and where the API uses it."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`AuthSessionResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `expires_at_ms` (integer, always present)
- `session_token` (string, always present)

## Used by

- Response of [`POST /v1/auth/session`](/api/identity/exchange-auth-session/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/AuthSessionResponseDto`
- [REST API overview](/api/)
