---
title: "UpdateCommunityRequestDto"
description: "Wire type UpdateCommunityRequestDto: `PATCH /v1/communities/{id}` request payload (`bba-community-update-v2`)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`UpdateCommunityRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `PATCH /v1/communities/{id}` request payload (`bba-community-update-v2`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `badges` (array of string or null, optional)
- `client_nonce_b64` (string, required)
- `description` (string or null, optional)
- `expected_version` (integer, required)
- `posting` (string or null, optional)
- `protocol_version` (always `2`, optional, default `2`)
- `rules` (string or null, optional)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)
- `staff_changes` (array of [`CommunityStaffChangeDto`](/api/schemas/community-staff-change-dto/) or null, optional)
- `tags` (array of string or null, optional)
- `title` (string or null, optional)
- `unlisted` (boolean or null, optional)
- `welcome_message` (string or null, optional)

## Used by

- Request body of [`PATCH /v1/communities/{id}`](/api/community/update-community/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/UpdateCommunityRequestDto`
- [REST API overview](/api/)
