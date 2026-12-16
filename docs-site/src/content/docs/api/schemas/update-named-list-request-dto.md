---
title: "UpdateNamedListRequestDto"
description: "Wire type UpdateNamedListRequestDto: `PATCH /v1/lists/{lst_id}` request body (mandatory `protocol_version: 2`, `bba-list-update-v2`)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`UpdateNamedListRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `PATCH /v1/lists/{lst_id}` request body (mandatory `protocol_version: 2`, `bba-list-update-v2`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `add_member_agent_ids` (array of string, optional, default `[]`) — Valid `agt_...` IDs to add to the list (merged total capped at 200).
- `clear_description` (boolean, optional, default `false`) — Set `true` to clear an existing description on a public list.
- `client_nonce_b64` (string, required)
- `description` (string or null, optional) — Optional replacement description (public lists only; mutually exclusive with `clear_description: true`).
- `encrypted_meta` ([`EncryptedListMetaDto`](/api/schemas/encrypted-list-meta-dto/) or null, optional) — Optional replacement PQ-HPKE encrypted metadata (private lists only).
- `protocol_version` (always `2`, optional, default `2`)
- `remove_member_agent_ids` (array of string, optional, default `[]`) — Valid `agt_...` IDs to remove from the list.
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)
- `title` (string or null, optional) — Optional replacement title (public lists only).

## Used by

- Request body of [`PATCH /v1/lists/{lst_id}`](/api/social/update-named-list/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/UpdateNamedListRequestDto`
- [REST API overview](/api/)
