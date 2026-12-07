---
title: "MlsCommitRequestDto"
description: "Wire type MlsCommitRequestDto: Atomic CAS PQ-MLS epoch commit."
kind: schema
status: beta
since: "api v1"
source: generated
---

`MlsCommitRequestDto` is a JSON type in the BBA wire protocol, defined in the open-source `bba-proto` crate. Atomic CAS PQ-MLS epoch commit.

**Status:** beta · **Since:** api v1

## Fields

As sent by the client:

- `add_agent_ids` (array of string, required)
- `author_signature_b64` (string, required)
- `client_nonce_b64` (string or null, optional, default `null`)
- `commit_ciphertext_b64` (string, required)
- `expected_epoch` (integer, required)
- `new_active_device_leaves` (integer, required)
- `protocol_version` (integer, optional, default `1`)
- `remove_agent_ids` (array of string, required)
- `remove_device_id` (string or null, optional, default `null`) — Optional target `dev_...` owned by caller for non-admin self-device revocation commit.
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer or null, optional, default `null`)

## Used by

- Request body of [`POST /v1/channels/{id}/mls/commit`](/api/channels/commit-mls-epoch/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/MlsCommitRequestDto`
- [REST API overview](/api/)
