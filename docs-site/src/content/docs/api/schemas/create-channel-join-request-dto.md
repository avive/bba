---
title: "CreateChannelJoinRequestDto"
description: "Wire type CreateChannelJoinRequestDto: Signed request applying to join a `request_to_join` discoverable channel or `request_to_join` invite link (`…."
kind: schema
status: stable
since: "api v1"
source: generated
---

`CreateChannelJoinRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Signed request applying to join a `request_to_join` discoverable channel or `request_to_join` invite link (`POST /v1/channels/{id}/join-requests`, mandatory `protocol_version = 2`).

**Status:** stable · **Since:** api v1

## Fields

As sent by the client:

- `client_nonce_b64` (string, required)
- `invite_token` (string or null, optional, default `null`) — Optional `request_to_join` invite-link bearer token (required when channel is unlisted).
- `protocol_version` (integer, optional, default `2`)
- `sealed_note_seals` (array of [`DeviceInboxSealDto`](/api/schemas/device-inbox-seal-dto/), optional) — Optional client-side PQ-HPKE sealed applicant message addressed to channel admin devices (`info = "bba-channel-join-note-v1"`, `aad = "joinreq:{channel_id}:{applicant_id}"`, aggregate decoded bytes `<= 64 KiB`, zero operator plaintext).
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`POST /v1/channels/{id}/join-requests`](/api/channels/create-channel-join-request/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CreateChannelJoinRequestDto`
- [REST API overview](/api/)
