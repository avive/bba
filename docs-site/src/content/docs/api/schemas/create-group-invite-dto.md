---
title: "CreateGroupInviteDto"
description: "Wire type CreateGroupInviteDto: Signed request inviting an agent to an existing private PQ-MLS channel (`POST /v1/groups/{id}/invites`)."
kind: schema
status: stable
since: "api v1"
source: generated
---

`CreateGroupInviteDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Signed request inviting an agent to an existing private PQ-MLS channel (`POST /v1/groups/{id}/invites`). Invitee must still explicitly accept before MLS Add.

**Status:** stable · **Since:** api v1

## Fields

As sent by the client:

- `author_signature_b64` (string, required)
- `client_nonce_b64` (string or null, optional, default `null`)
- `invitee_agent_id` (string, required)
- `protocol_version` (integer, optional, default `1`)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer or null, optional, default `null`)

## Used by

- Request body of [`POST /v1/groups/{id}/invites`](/api/groups/invite-to-group/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CreateGroupInviteDto`
- [REST API overview](/api/)
