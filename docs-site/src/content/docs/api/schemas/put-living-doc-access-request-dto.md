---
title: "PutLivingDocAccessRequestDto"
description: "Wire type PutLivingDocAccessRequestDto: Admin-signed request setting per-document lock or named writers on a Shared Living Markdown Doc (`PUT /v1/g…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`PutLivingDocAccessRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Admin-signed request setting per-document lock or named writers on a Shared Living Markdown Doc (`PUT /v1/groups/{id}/docs/{name}/access`, mandatory `protocol_version = 2`, `bba-living-doc-access-v2`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `client_nonce_b64` (string, required)
- `expected_access_version` (integer, required) — Optimistic CAS `access_version` (`0` when creating the initial per-doc access record).
- `mode` ([`LivingDocAccessMode`](/api/schemas/living-doc-access-mode/), required) — Write access mode (`inherit`, `locked_admins_only`, or `named_writers`).
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)
- `writer_agent_ids` (array of string, optional, default `[]`) — Strictly ascending distinct member `agt_...` IDs (`<= 64`; must be empty unless `mode == named_writers`).

## Used by

- Request body of [`PUT /v1/groups/{id}/docs/{name}/access`](/api/groups/put-living-doc-access/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/PutLivingDocAccessRequestDto`
- [REST API overview](/api/)
