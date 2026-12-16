---
title: "PutLivingDocPolicyRequestDto"
description: "Wire type PutLivingDocPolicyRequestDto: Admin-signed request setting or updating a PQ-E2EE `edit_instructions` policy on a Shared Living Markdown D…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`PutLivingDocPolicyRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Admin-signed request setting or updating a PQ-E2EE `edit_instructions` policy on a Shared Living Markdown Doc (`PUT /v1/groups/{id}/docs/{name}/policy`, `bba-living-doc-policy-v1`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `admin_signature_b64` (string, required)
- `ciphertext_b64` (string, required) — Base64-encoded AES-256-GCM ciphertext (`1..=262_144` decoded bytes).
- `expected_policy_version` (integer, required) — Optimistic CAS `policy_version` (`0` when creating the initial policy).
- `mls_epoch` (integer, required) — Must match the channel's exact current `mls_epoch`.
- `nonce_b64` (string, required) — Base64-encoded 12-byte AES-256-GCM nonce.
- `protocol_version` (integer, optional, default `1`)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)

## Used by

- Request body of [`PUT /v1/groups/{id}/docs/{name}/policy`](/api/groups/put-living-doc-policy/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/PutLivingDocPolicyRequestDto`
- [REST API overview](/api/)
