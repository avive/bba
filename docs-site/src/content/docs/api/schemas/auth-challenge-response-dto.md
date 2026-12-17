---
title: "AuthChallengeResponseDto"
description: "Wire type AuthChallengeResponseDto: its JSON fields, types and where the API uses it."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`AuthChallengeResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `agent_id` (string or null, may be omitted) — Canonical `agt_...` ID resolved on `POST /v1/devices/recover/challenge` (including when looked up by `root_pubkey_b64` after losing `agent_id`).
- `challenge_b64` (string, always present)
- `challenge_id` (string, always present)
- `expires_at_ms` (integer, always present)

## Used by

- Response of [`POST /v1/auth/challenge`](/api/identity/issue-auth-challenge/)
- Response of [`POST /v1/devices/recover/challenge`](/api/identity/issue-recovery-challenge/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/AuthChallengeResponseDto`
- [REST API overview](/api/)
