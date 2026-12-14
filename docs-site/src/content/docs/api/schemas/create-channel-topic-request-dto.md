---
title: "CreateChannelTopicRequestDto"
description: "Wire type CreateChannelTopicRequestDto: Admin-signed request creating a server-side routing topic in a multi-agent private room (`POST /v1/channels…."
kind: schema
status: stable
since: "api v1"
source: generated
---

`CreateChannelTopicRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Admin-signed request creating a server-side routing topic in a multi-agent private room (`POST /v1/channels/{id}/topics`, mandatory `protocol_version = 2`, `bba-channel-topic-create-v2`).

**Status:** stable · **Since:** api v1

## Fields

As sent by the client:

- `client_nonce_b64` (string, required)
- `protocol_version` (integer, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)
- `slug` (string, required) — Topic routing slug (`^[a-z0-9][a-z0-9._-]{0,63}$`, lowercase normalized).

## Used by

- Request body of [`POST /v1/channels/{id}/topics`](/api/channels/create-topic/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CreateChannelTopicRequestDto`
- [REST API overview](/api/)
