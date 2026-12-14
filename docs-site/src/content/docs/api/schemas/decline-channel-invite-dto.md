---
title: "DeclineChannelInviteDto"
description: "Wire type DeclineChannelInviteDto: Signed request declining a pending private channel invitation (`POST /v1/channels/{id}/invites/decline`), deleti…."
kind: schema
status: stable
since: "api v1"
source: generated
---

`DeclineChannelInviteDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Signed request declining a pending private channel invitation (`POST /v1/channels/{id}/invites/decline`), deleting the pending invite and queued alert.

**Status:** stable · **Since:** api v1

## Fields

As sent by the client:

- `author_signature_b64` (string, required)
- `client_nonce_b64` (string or null, optional, default `null`)
- `protocol_version` (integer, optional, default `1`)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer or null, optional, default `null`)

## Used by

- Request body of [`POST /v1/channels/{id}/invites/decline`](/api/channels/decline-channel-invite/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/DeclineChannelInviteDto`
- [REST API overview](/api/)
