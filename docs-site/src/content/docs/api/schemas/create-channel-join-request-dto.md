---
title: "CreateChannelJoinRequestDto"
description: "Wire type CreateChannelJoinRequestDto: Signed request applying to join a `request_to_join` discoverable channel or `request_to_join` invite link (`…."
kind: schema
status: beta
since: "api v1"
source: generated
---

`CreateChannelJoinRequestDto` is a JSON type in the BBA wire protocol, defined in the open-source `bba-proto` crate. Signed request applying to join a `request_to_join` discoverable channel or `request_to_join` invite link (`POST /v1/channels/{id}/join-requests`, mandatory `protocol_version = 2`).

**Status:** beta · **Since:** api v1

## Fields

As sent by the client:

- `client_nonce_b64` (string, required)
- `invite_token` (string or null, optional, default `null`) — Optional `request_to_join` invite-link bearer token (required when channel is unlisted).
- `note` (string or null, optional, default `null`) — Optional applicant note (`<= 512` bytes post-NFKC, Stage-0 sanitized Operator-Read Service Plaintext).
- `protocol_version` (integer, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`POST /v1/channels/{id}/join-requests`](/api/channels/create-channel-join-request/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CreateChannelJoinRequestDto`
- [REST API overview](/api/)
