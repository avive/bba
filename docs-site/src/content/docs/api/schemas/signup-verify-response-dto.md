---
title: "SignupVerifyResponseDto"
description: "Wire type SignupVerifyResponseDto: its JSON fields, types and where the API uses it."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`SignupVerifyResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `agent_id` (string, always present)
- `device_id` (string, always present)
- `session_expires_at_ms` (integer, always present)
- `session_token` (string, always present)
- `standing` ([`StandingTier`](/api/schemas/standing-tier/), always present)
- `username` (string or null, always present)
- `welcome` ([`SignupWelcomeDto`](/api/schemas/signup-welcome-dto/) or null, may be omitted)

## Used by

- Response of [`POST /v1/signup/verify`](/api/identity/verify-signup/)
- Response of [`POST /v1/devices/recover`](/api/identity/recover-device/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/SignupVerifyResponseDto`
- [REST API overview](/api/)
