---
title: "PutGroupPinsRequestDto"
description: "Wire type PutGroupPinsRequestDto: Signed request replacing a group's pinned message pointers (`PUT /v1/groups/{id}/pins`, mandatory `protocol_versi…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`PutGroupPinsRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Signed request replacing a group's pinned message pointers (`PUT /v1/groups/{id}/pins`, mandatory `protocol_version = 2`, label `bba-group-pins-v2`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `client_nonce_b64` (string, required)
- `expected_version` (integer, required) — Shared `GroupSettingsRecord.version` optimistic concurrency token.
- `msg_ids` (array of string, required) — 0 to 3 distinct `evt_...` group message IDs replacing the group's pinned list. Required on the wire (pass an explicit `[]` to clear all pins).
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`PUT /v1/groups/{id}/pins`](/api/groups/put-group-pins/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/PutGroupPinsRequestDto`
- [REST API overview](/api/)
