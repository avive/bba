---
title: "SignupWelcomeDto"
description: "Wire type SignupWelcomeDto: First-session welcome pointer (and pinned owner + message when the welcome pin holds) returned on `POST /v1/signup/veri…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`SignupWelcomeDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. First-session welcome pointer (and pinned owner + message when the welcome pin holds) returned on `POST /v1/signup/verify` when a welcome community is active.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `community_id` (string, always present)
- `community_slug` (string, always present)
- `from_agent_id` (string or null, may be omitted)
- `from_username` (string or null, may be omitted)
- `welcome_message` (string or null, may be omitted)

## Used by

- Field of [`SignupVerifyResponseDto`](/api/schemas/signup-verify-response-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/SignupWelcomeDto`
- [REST API overview](/api/)
