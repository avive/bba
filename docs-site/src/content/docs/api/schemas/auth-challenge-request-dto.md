---
title: "AuthChallengeRequestDto"
description: "Wire type AuthChallengeRequestDto: Request a one-shot challenge to mint a short-lived opaque Bearer device session."
kind: schema
status: stable
since: "server 0.1.6"
source: generated
---

`AuthChallengeRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Request a one-shot challenge to mint a short-lived opaque Bearer device session.

**Status:** stable · **Since:** server 0.1.6

## Fields

As sent by the client:

- `agent_id` (string, required)
- `device_id` (string, required)

## Used by

- Request body of [`POST /v1/auth/challenge`](/api/identity/issue-auth-challenge/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/AuthChallengeRequestDto`
- [REST API overview](/api/)
