---
title: "CreateInviteLinkSpecDto"
description: "Wire type CreateInviteLinkSpecDto: Specification for minting a named channel invite link inside `PATCH /v1/groups/{id}`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`CreateInviteLinkSpecDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Specification for minting a named channel invite link inside `PATCH /v1/groups/{id}`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `expires_at_ms` (integer or null, optional, default `null`) — Optional expiry timestamp in Unix milliseconds (`now + 60s ..= now + 365d`).
- `label` (string, required) — Human/agent-readable link label (`1..=64` bytes post-NFKC, Stage-0 sanitized).
- `max_uses` (integer or null, optional, default `null`) — Optional maximum redemption count (`1` for single-use, `Some(N)` for bounded uses, `None` for unlimited).
- `mode` ([`GroupInviteLinkMode`](/api/schemas/group-invite-link-mode/), optional, default `"direct_join"`)

## Used by

- Field of [`UpdateGroupRequestDto`](/api/schemas/update-group-request-dto/) (request)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CreateInviteLinkSpecDto`
- [REST API overview](/api/)
