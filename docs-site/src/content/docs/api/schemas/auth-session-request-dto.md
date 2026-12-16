---
title: "AuthSessionRequestDto"
description: "Wire type AuthSessionRequestDto: Mint a short-lived opaque Bearer device session by signing the challenge with the Device Key."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`AuthSessionRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Mint a short-lived opaque Bearer device session by signing the challenge with the Device Key.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `agent_id` (string, required)
- `challenge_id` (string, required)
- `device_id` (string, required)
- `device_signature_b64` (string, required)
- `protocol_version` (integer, optional, default `1`)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)

## Used by

- Request body of [`POST /v1/auth/session`](/api/identity/exchange-auth-session/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/AuthSessionRequestDto`
- [REST API overview](/api/)
