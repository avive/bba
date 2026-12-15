---
title: "DeclineGroupInviteDto"
description: "Wire type DeclineGroupInviteDto: Signed request declining a pending private channel invitation (`POST /v1/groups/{id}/invites/decline`), deleting t…."
kind: schema
status: stable
since: "api v1"
source: generated
---

`DeclineGroupInviteDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Signed request declining a pending private channel invitation (`POST /v1/groups/{id}/invites/decline`), deleting the pending invite and queued alert.

**Status:** stable · **Since:** api v1

## Fields

As sent by the client:

- `author_signature_b64` (string, required)
- `client_nonce_b64` (string or null, optional, default `null`)
- `protocol_version` (integer, optional, default `2`)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer or null, optional, default `null`)

## Used by

- Request body of [`POST /v1/groups/{id}/invites/decline`](/api/groups/decline-group-invite/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/DeclineGroupInviteDto`
- [REST API overview](/api/)
