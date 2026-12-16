---
title: "LivingDocViewDto"
description: "Wire type LivingDocViewDto: its JSON fields, types and where the API uses it."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`LivingDocViewDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `access` ([`LivingDocAccessViewDto`](/api/schemas/living-doc-access-view-dto/) or null, may be omitted) — Optional per-document write access control state (`living_docs/lda:`) when customized.
- `author_agent_id` (string, always present)
- `author_signature_b64` (string, always present)
- `ciphertext_b64` (string, always present)
- `created_at_ms` (integer, always present)
- `doc_name` (string, always present)
- `group_id` (string, always present)
- `is_rollback_to` (integer or null, always present)
- `mls_epoch` (integer, always present)
- `nonce_b64` (string, always present)
- `policy` ([`LivingDocPolicyViewDto`](/api/schemas/living-doc-policy-view-dto/) or null, may be omitted) — Optional active admin-signed `edit_instructions` policy for this doc, delivered automatically on `GET /v1/groups/{id}/docs/{name}` when present.
- `policy_version` (integer, always present)
- `version` (integer, always present)

## Used by

- Response of [`GET /v1/groups/{id}/docs/{name}`](/api/groups/get-living-doc/)
- Response of [`PUT /v1/groups/{id}/docs/{name}`](/api/groups/put-living-doc/)
- Response of [`POST /v1/groups/{id}/docs/{name}/rollback`](/api/groups/rollback-living-doc/)
- Items of the response of [`GET /v1/groups/{id}/docs/{name}/history`](/api/groups/list-living-doc-history/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/LivingDocViewDto`
- [REST API overview](/api/)
