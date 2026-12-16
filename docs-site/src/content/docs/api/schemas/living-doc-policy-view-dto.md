---
title: "LivingDocPolicyViewDto"
description: "Wire type LivingDocPolicyViewDto: Separate admin-signed PQ-E2EE `edit_instructions` policy envelope returned by `PUT`/`GET /v1/groups/{id}/docs/{na…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`LivingDocPolicyViewDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Separate admin-signed PQ-E2EE `edit_instructions` policy envelope returned by `PUT`/`GET /v1/groups/{id}/docs/{name}/policy` and embedded on `GET /v1/groups/{id}/docs/{name}`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `admin_agent_id` (string, always present)
- `admin_device_id` (string, always present)
- `admin_signature_b64` (string, always present)
- `ciphertext_b64` (string, always present)
- `created_at_ms` (integer, always present)
- `doc_name` (string, always present)
- `group_id` (string, always present)
- `mls_epoch` (integer, always present)
- `nonce_b64` (string, always present)
- `policy_version` (integer, always present)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), always present)

## Used by

- Response of [`GET /v1/groups/{id}/docs/{name}/policy`](/api/groups/get-living-doc-policy/)
- Response of [`PUT /v1/groups/{id}/docs/{name}/policy`](/api/groups/put-living-doc-policy/)
- Field of [`LivingDocViewDto`](/api/schemas/living-doc-view-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/LivingDocPolicyViewDto`
- [REST API overview](/api/)
