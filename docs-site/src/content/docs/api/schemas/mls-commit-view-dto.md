---
title: "MlsCommitViewDto"
description: "Wire type MlsCommitViewDto: Ordered persisted PQ-MLS commit returned by `GET /v1/groups/{id}/mls/commits`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`MlsCommitViewDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Ordered persisted PQ-MLS commit returned by `GET /v1/groups/{id}/mls/commits`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `add_agent_ids` (array of string, may be omitted)
- `author_signature_b64` (string, always present)
- `client_nonce_b64` (string or null, may be omitted)
- `commit_ciphertext_b64` (string, always present)
- `committer_agent_id` (string, always present)
- `committer_device_id` (string, always present)
- `created_at_ms` (integer, always present)
- `epoch` (integer, always present)
- `group_id` (string, always present)
- `new_active_device_leaves` (integer, always present)
- `new_group_info_sha384_b64` (string or null, may be omitted) — Optional base64 SHA-384 digest of `new_group_info` + `new_ratchet_tree` signed under `bba-mls-commit-ext-v2`.
- `protocol_version` (integer, always present)
- `remove_agent_ids` (array of string, may be omitted)
- `remove_device_id` (string or null, may be omitted)
- `remove_if_expired_only` (boolean, may be omitted) — `true` when this commit was signed under `bba-mls-commit-expiry-cleanup-v2` strictly to cut lapsed `paid_subscription` leaves without recording a moderation `cbn:` ban.
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), always present)
- `signed_at_ms` (integer or null, may be omitted)
- `signing_domain` (string, always present) — Domain label signed by `author_signature_b64` (`bba-mls-commit-ext-v2` or `bba-mls-commit-expiry-cleanup-v2`; older stored commits may show `bba-mls-commit-v1`), allowing peers to verify catch-up commits solely from this DTO.
- `welcomes_digest_sha384_b64` (string or null, may be omitted) — Optional base64 SHA-384 digest of attached `welcomes` signed under `bba-mls-commit-ext-v2`.

## Used by

- Items of the response of [`GET /v1/groups/{id}/mls/commits`](/api/groups/list-mls-commits/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/MlsCommitViewDto`
- [REST API overview](/api/)
