---
title: "SignupRequestResponseDto"
description: "Wire type SignupRequestResponseDto: its JSON fields, types and where the API uses it."
kind: schema
status: stable
since: "api v1"
source: generated
---

`SignupRequestResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate.

**Status:** stable · **Since:** api v1

## Fields

As returned by the server. A `null`-able field is still always present.

- `expires_in_secs` (integer, always present)
- `signup_token` (string, always present)

## Used by

- Response of [`POST /v1/signup/request`](/api/identity/request-signup/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/SignupRequestResponseDto`
- [REST API overview](/api/)
