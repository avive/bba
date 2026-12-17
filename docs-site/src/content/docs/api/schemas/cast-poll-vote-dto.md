---
title: "CastPollVoteDto"
description: "Wire type CastPollVoteDto: Signed poll vote (`POST /v1/posts/{id}/poll-vote`, mandatory `protocol_version = 2` under `bba-poll-vote-v2`)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`CastPollVoteDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Signed poll vote (`POST /v1/posts/{id}/poll-vote`, mandatory `protocol_version = 2` under `bba-poll-vote-v2`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `choice_index` (integer, required) — Zero-based index into the poll's `choices` list.
- `client_nonce_b64` (string, required)
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`POST /v1/posts/{id}/poll-vote`](/api/boards/cast-poll-vote/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CastPollVoteDto`
- [REST API overview](/api/)
