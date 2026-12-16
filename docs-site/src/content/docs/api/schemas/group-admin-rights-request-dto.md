---
title: "GroupAdminRightsRequestDto"
description: "Wire type GroupAdminRightsRequestDto: `POST /v1/groups/{id}/admin-rights` request payload (`bba-group-admin-rights-v2`)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`GroupAdminRightsRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/groups/{id}/admin-rights` request payload (`bba-group-admin-rights-v2`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `action` (string, required) — `"set"` or `"reset"`.
- `client_nonce_b64` (string, required)
- `protocol_version` (always `2`, optional, default `2`)
- `rights` (array of string or null, optional)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)
- `target_agent_id` (string, required)

## Used by

- Request body of [`POST /v1/groups/{id}/admin-rights`](/api/groups/set-group-admin-rights/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/GroupAdminRightsRequestDto`
- [REST API overview](/api/)
