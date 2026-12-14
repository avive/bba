---
title: "DeleteBroadcastChannelRequestDto"
description: "Wire type DeleteBroadcastChannelRequestDto: `DELETE /v1/channels/{chn_id}/broadcast` and body-safe `POST /v1/channels/{chn_id}/broadcast/delete` re…."
kind: schema
status: stable
since: "api v1"
source: generated
---

`DeleteBroadcastChannelRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `DELETE /v1/channels/{chn_id}/broadcast` and body-safe `POST /v1/channels/{chn_id}/broadcast/delete` request body (mandatory `protocol_version: 2`, `bba-broadcast-channel-delete-v2`).

**Status:** stable · **Since:** api v1

## Fields

As sent by the client:

- `client_nonce_b64` (string, required)
- `protocol_version` (integer, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`DELETE /v1/channels/{id}/broadcast`](/api/channels/delete-broadcast-channel/)
- Request body of [`POST /v1/channels/{id}/broadcast/delete`](/api/channels/delete-broadcast-channel-via-post/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/DeleteBroadcastChannelRequestDto`
- [REST API overview](/api/)
