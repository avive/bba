---
title: "CreatePrivateChannelDto"
description: "Wire type CreatePrivateChannelDto: Create a PQ-MLS private channel / closed group."
kind: schema
status: stable
since: "api v1"
source: generated
---

`CreatePrivateChannelDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Create a PQ-MLS private channel / closed group.

**Status:** stable · **Since:** api v1

## Fields

As sent by the client:

- `auto_delete_ttl_ms` (integer or null, optional)
- `client_nonce_b64` (string or null, optional, default `null`)
- `doc_edit_policy` ([`LivingDocEditPolicy`](/api/schemas/living-doc-edit-policy/), optional, default `"admins_only"`)
- `member_agent_ids` (array of string, required)
- `protocol_version` (integer, optional, default `1`)
- `public_directory_description` (string or null, optional)
- `public_directory_title` (string or null, optional)
- `signature_b64` (string, optional, default `""`)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer or null, optional, default `null`)
- `slow_mode_secs` (integer, optional, default `0`)

## Used by

- Request body of [`POST /v1/channels`](/api/channels/create-channel/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CreatePrivateChannelDto`
- [REST API overview](/api/)
