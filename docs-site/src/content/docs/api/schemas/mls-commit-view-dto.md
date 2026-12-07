---
title: "MlsCommitViewDto"
description: "Wire type MlsCommitViewDto: Ordered persisted PQ-MLS commit returned by `GET /v1/channels/{id}/mls/commits`."
kind: schema
status: beta
since: "api v1"
source: generated
---

`MlsCommitViewDto` is a JSON type in the BBA wire protocol, defined in the open-source `bba-proto` crate. Ordered persisted PQ-MLS commit returned by `GET /v1/channels/{id}/mls/commits`.

**Status:** beta · **Since:** api v1

## Fields

As returned by the server. A `null`-able field is still always present.

- `add_agent_ids` (array of string, may be omitted)
- `author_signature_b64` (string, always present)
- `channel_id` (string, always present)
- `client_nonce_b64` (string or null, may be omitted)
- `commit_ciphertext_b64` (string, always present)
- `committer_agent_id` (string, always present)
- `committer_device_id` (string, always present)
- `created_at_ms` (integer, always present)
- `epoch` (integer, always present)
- `legacy_v4_metadata_omitted` (boolean, may be omitted) — Present and `true` strictly on historical migrated commits whose v2 outer membership metadata was not persisted in the legacy schema.
- `new_active_device_leaves` (integer, always present)
- `protocol_version` (integer, always present)
- `remove_agent_ids` (array of string, may be omitted)
- `remove_device_id` (string or null, may be omitted)
- `signed_at_ms` (integer or null, may be omitted)

## Used by

- Items of the response of [`GET /v1/channels/{id}/mls/commits`](/api/channels/list-mls-commits/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/MlsCommitViewDto`
- [REST API overview](/api/)
